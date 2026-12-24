//! The words of the two waits of a pile procedure (rule 700.3). The waits are
//! an ordinary object choice and an ordinary choice between two numbers. The
//! program that follows them names the two piles, so the words come from it.
//!
//! A face-down pile shows the number of its cards only.
#![forbid(clippy::wildcard_enum_match_arm)]

use std::collections::BTreeMap;

use crate::game::MagicEngine;
use crate::state::{EvaluationValue, ObjectReference, ProgramEvaluation, ZoneKind};
use vizier_rules::{ObjectPredicate, Operation, PILE_CHOSEN_CAPTURE, PILE_FACES_CAPTURE, Register};

/// The pending program and the instructions after its wait.
fn following(engine: &MagicEngine) -> Option<(&ProgramEvaluation, &[Operation])> {
    let evaluation = engine.in_flight.as_ref()?.evaluation.as_ref()?;
    let (program, _) = engine.pack.verified_program(evaluation.program)?;
    let cursor = &evaluation.continuation.cursor;
    let (block, next) = match cursor.frames.last() {
        Some(frame) => (
            crate::game::evaluator::sequence::block_at(&program.operations, &frame.path).ok()?,
            frame.next,
        ),
        None => (program.operations.as_slice(), cursor.root_next),
    };
    Some((evaluation, block.get(usize::try_from(next).ok()?..)?))
}

/// The registers of the first pile, the second pile and the face-down mask,
/// from the branch that takes the first pile.
fn named(operations: &[Operation]) -> Option<(Register, Register, Register)> {
    operations.iter().find_map(|operation| {
        let Operation::If {
            then_operations, ..
        } = operation
        else {
            return None;
        };
        let [
            Operation::Capture {
                capture_tag: PILE_CHOSEN_CAPTURE,
                value: first,
            },
            Operation::Capture { value: second, .. },
            Operation::Capture {
                capture_tag: PILE_FACES_CAPTURE,
                value: faces,
            },
        ] = then_operations.as_slice()
        else {
            return None;
        };
        Some((*first, *second, *faces))
    })
}

/// Whether the pending object choice makes the first pile.
pub(in crate::game) fn separating(engine: &MagicEngine) -> bool {
    following(engine).is_some_and(|(_, operations)| {
        named(operations).is_some()
            && operations.iter().take(4).any(|operation| {
                matches!(
                    operation,
                    Operation::SelectMatching {
                        predicate: ObjectPredicate::Not(_),
                        ..
                    }
                )
            })
    })
}

/// The label of one pile in the choice between the two.
pub(in crate::game) fn label(engine: &MagicEngine, index: u16) -> Option<String> {
    let (evaluation, operations) = following(engine)?;
    let (first, second, faces) = named(operations)?;
    let value = |register: Register| {
        evaluation
            .continuation
            .registers
            .values
            .get(usize::from(register.index))?
            .as_ref()
    };
    let (register, bit, title) = match index {
        0 => (first, 1, "First pile"),
        1 => (second, 2, "Second pile"),
        _ => return None,
    };
    let EvaluationValue::ObjectSet(pile) = value(register)? else {
        return None;
    };
    let EvaluationValue::Int(mask) = value(faces)? else {
        return None;
    };
    if pile.is_empty() {
        return Some(format!("{title} (empty)"));
    }
    if mask & bit != 0 {
        return Some(format!("{title} ({} face-down cards)", pile.len()));
    }
    // One entry for each name, with its count, in the order of the pile.
    let mut places = BTreeMap::new();
    let mut names: Vec<(&str, usize)> = Vec::new();
    for reference in pile {
        let name = name(engine, reference);
        let place = *places.entry(name).or_insert_with(|| {
            names.push((name, 0));
            names.len() - 1
        });
        names[place].1 += 1;
    }
    let listed = names
        .into_iter()
        .map(|(name, count)| {
            if count == 1 {
                name.to_owned()
            } else {
                format!("{name} x{count}")
            }
        })
        .collect::<Vec<_>>();
    Some(format!("{title} ({})", listed.join(", ")))
}

/// The name of an object of a face-up pile. A face-down object and a card of a
/// hand have none (rules 400.2 and 708.2).
fn name<'a>(engine: &'a MagicEngine, reference: &ObjectReference) -> &'a str {
    let ObjectReference::Live(object) = reference else {
        return "a departed object";
    };
    let in_hand = engine
        .owner(*object)
        .is_some_and(|owner| engine.object_in_player_region(*object, ZoneKind::Hand, owner));
    if in_hand || crate::game::face_down_cast::is_face_down(engine, *object) {
        return "a hidden card";
    }
    let catalog = engine.pack.catalog();
    engine
        .card_definition(*object)
        .and_then(|card| catalog.card(card))
        .and_then(|definition| catalog.registries.card_names.get(definition.name))
        .map_or("a token", |name| name.external_id.as_str())
}

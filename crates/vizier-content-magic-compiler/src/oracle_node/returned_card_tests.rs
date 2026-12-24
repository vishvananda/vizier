//! The card that an event put into a graveyard: the bodies that read it, and
//! the near misses that the engine cannot run in printed order.

use super::tests::probe_source;
use vizier_rules::{ActionKind, Operation, ProposalKind, ValueType};

fn compile(text: &str) -> Option<crate::CompiledCard> {
    let rules = crate::default_ruleset().unwrap();
    let compiler = crate::OracleGrammarCompiler::shared().unwrap();
    let source = probe_source("Creature — Skeleton", text);
    let (_, result) = compiler.compile_with_path(&source, &rules);
    result.ok()
}

fn validate(card: crate::CompiledCard) {
    let rules = crate::default_ruleset().unwrap();
    let linked = crate::ruleset_for_cards(&rules, std::slice::from_ref(&card)).unwrap();
    let catalog = crate::build_catalog(vec![card], &linked).unwrap();
    vizier_content_magic::validate_catalog(&catalog, &linked).unwrap();
}

fn guarded_move(operations: &[Operation]) -> bool {
    operations.iter().any(|operation| {
        matches!(operation, Operation::If { then_operations, .. }
        if then_operations.iter().any(|inner| matches!(inner, Operation::ProposeEvent {
            kind: ProposalKind::ZoneMove, ..
        })))
    })
}

const CAPTURE: [crate::TriggerCapture; 1] = [crate::TriggerCapture::ZoneChangeSuccessor];

#[test]
fn a_condition_on_the_departed_permanent_keeps_the_card_binding() {
    let card = compile(
        "When this creature dies, if it was a creature, return it to the battlefield under its owner's control.",
    )
    .expect("conditional return");
    let ability = card.abilities.last().unwrap();
    assert_eq!(
        ability.trigger_captures.as_deref(),
        Some(CAPTURE.as_slice())
    );
    assert!(guarded_move(&ability.program.operations));
    validate(card);
}

#[test]
fn a_delayed_body_keeps_the_card_that_the_creator_captured() {
    let card = compile(
        "Whenever another creature you control dies, return it to its owner's hand at the beginning of the next end step.",
    )
    .expect("delayed return");
    let creator = card
        .abilities
        .iter()
        .find(|ability| ability.trigger_captures.as_deref() == Some(CAPTURE.as_slice()))
        .expect("creator");
    let operations = creator.program.operations.as_slice();
    // The recipient of the schedule accepts a capture, the boundary and the
    // registration, and no zone test.
    assert!(matches!(
        operations,
        [
            Operation::Capture { value, .. },
            Operation::ConstScheduleBoundary { .. },
            Operation::ApplyAction {
                kind: ActionKind::ScheduleProgram,
                ..
            },
            Operation::Return,
        ] if value.value_type == ValueType::Object
    ));
    assert!(
        card.abilities
            .iter()
            .any(|ability| guarded_move(&ability.program.operations))
    );
    validate(card);
}

/// The returned card is on the battlefield when the next instruction selects
/// the creatures (rule 608.2c), so the move commits before that selection.
#[test]
fn a_committed_return_is_before_the_selection_that_reads_it() {
    let text = "When this creature dies, return it to the battlefield under its owner's control, then put a +1/+1 counter on each creature you control.";
    let card = compile(text).expect("committed return");
    let operations = &card.abilities.last().unwrap().program.operations;
    let moved = operations
        .iter()
        .position(|operation| {
            matches!(
                operation,
                Operation::ProposeEventWithResult {
                    kind: ProposalKind::ZoneMove,
                    ..
                }
            )
        })
        .expect("committed return");
    assert!(operations[moved + 1..].iter().any(|operation| matches!(
        operation,
        Operation::Select { .. } | Operation::Query { .. }
    )));
    validate(card);
}

#[test]
fn a_move_that_the_next_instruction_cannot_see_refuses() {
    for text in [
        // The zone test would not see the earlier destruction.
        "When this creature dies, destroy target creature, then return this card to its owner's hand.",
        // The schedule is not the last instruction of its creator.
        "When this creature dies, return it to its owner's hand at the beginning of the next end step and you skip your next draw step.",
    ] {
        assert!(compile(text).is_none(), "{text}");
    }
}

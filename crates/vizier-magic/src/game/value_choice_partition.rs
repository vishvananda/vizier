//! Name the seat being classified, independently of the controller making
//! the decision. Only the controller sees this scalar decision.
#![forbid(clippy::wildcard_enum_match_arm)]

use crate::game::MagicEngine;
use crate::state::EvaluationValue;
use vizier_rules::{DecisionKind, GATHERED_PLAYERS_CAPTURE, Operation, SelectorKind};

/// The turn-order loop asks the controller a Boolean for each seat. A yes
/// gathers that seat, and a no leaves it in the complement. A player deciding
/// whether to participate personally has a different chooser register.
pub(super) fn label(engine: &MagicEngine, friend: bool) -> Option<String> {
    let evaluation = engine.in_flight.as_ref()?.evaluation.as_ref()?;
    let [frame] = evaluation.continuation.cursor.frames.as_slice() else {
        return None;
    };
    let iteration = frame.iteration.as_ref()?;
    let [step] = frame.path.as_slice() else {
        return None;
    };
    let at = usize::try_from(step.instruction).ok()?;
    let (program, _) = engine.pack.verified_program(evaluation.program)?;
    let [
        Operation::Select {
            out: seats,
            selector: SelectorKind::PlayersInTurnOrder,
            ..
        },
        Operation::ForEach {
            collection,
            item,
            operations,
            ..
        },
    ] = program.operations.get(at.checked_sub(1)?..=at)?
    else {
        return None;
    };
    let [
        Operation::Select {
            out: options,
            selector: SelectorKind::BooleanOptions,
            ..
        },
        Operation::Choose {
            out,
            player,
            options: offered,
            kind: DecisionKind::Boolean,
            maximum: 1,
            ..
        },
        Operation::If {
            condition,
            then_operations,
            else_operations,
        },
    ] = operations.as_slice()
    else {
        return None;
    };
    let [
        Operation::Capture {
            capture_tag: GATHERED_PLAYERS_CAPTURE,
            value,
        },
    ] = then_operations.as_slice()
    else {
        return None;
    };
    if seats != collection
        || item.index != iteration.item
        || item != value
        || !program.parameters.contains(player)
        || options != offered
        || out != condition
        || !else_operations.is_empty()
    {
        return None;
    }
    let index = usize::try_from(iteration.next.checked_sub(1)?).ok()?;
    let EvaluationValue::Player(seat) = iteration.values.get(index)? else {
        return None;
    };
    let word = if friend { "Friend" } else { "Foe" };
    Some(format!("Player {}: {word}", seat.0))
}

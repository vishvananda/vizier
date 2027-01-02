//! Persist only the captures consumed by the continuous program, not VM scratch.
use super::super::{EvaluationError, ProgramEffect, RegisterFile, RuntimeQueries, RuntimeValue};
use super::{ability_value, duration_value, program_captures};
use std::borrow::Cow;
use std::collections::{BTreeMap, BTreeSet};
use vizier_content_magic::continuous_group::continuous_group;
use vizier_rules::{ActionKind, Register};
fn evaluate(
    kind: ActionKind,
    queries: &dyn RuntimeQueries,
    inputs: &[Register],
    registers: &RegisterFile,
    captures: &BTreeMap<u16, RuntimeValue>,
    invalid: &BTreeSet<u16>,
    effects: &mut Vec<ProgramEffect>,
) -> Result<(), EvaluationError> {
    // The arrival effect also names the move that it belongs to.
    let (movement, ability, duration) = match inputs {
        [ability, duration] => (None, ability, duration),
        [target, region, controller, ability, duration] => {
            let movement =
                super::super::evaluate_zone_move(&[*target, *region, *controller], registers)?;
            (Some(movement), ability, duration)
        }
        _ => return Err(EvaluationError::UnsupportedAction(kind)),
    };
    if movement.is_some() != (kind == ActionKind::EntryContinuousEffect) {
        return Err(EvaluationError::UnsupportedAction(kind));
    }
    let ability = ability_value(registers, ability.index)?;
    let required = queries.continuous_capture_tags(ability);
    let consumed = |tag: &u16| required.as_ref().is_none_or(|tags| tags.contains(tag));
    // A write removes the captures of the later creations, so the highest
    // range with a capture is the one that this creation wrote. The other
    // creations of the ability keep their own captures and illegal targets.
    let group = captures
        .keys()
        .chain(invalid)
        .filter(|tag| consumed(tag))
        .map(|tag| continuous_group(*tag))
        .max()
        .unwrap_or(0);
    let current = |tag: &u16| consumed(tag) && continuous_group(*tag) == group;
    if invalid.iter().any(current) {
        return Ok(());
    }
    let selected = captures
        .iter()
        .filter(|(tag, value)| current(tag) && travels(queries, value))
        .map(|(tag, value)| (*tag, value.clone()))
        .collect();
    let duration = duration_value(registers, duration.index)?;
    let captures = program_captures(&selected)?;
    if let Some(movement) = movement {
        effects.push(ProgramEffect::EntryContinuousEffect {
            movement,
            resolution: None,
            ability,
            duration,
            captures,
        });
    } else if kind == ActionKind::AttachmentContinuousEffect {
        effects.push(ProgramEffect::AttachmentContinuousEffect {
            resolution: None,
            ability,
            duration,
            captures,
        });
    } else {
        effects.push(ProgramEffect::CreateContinuousEffect {
            resolution: None,
            ability,
            duration,
            captures,
        });
    }
    Ok(())
}

pub(crate) fn dispatch(
    queries: &dyn RuntimeQueries,
    kind: ActionKind,
    inputs: &[Register],
    registers: &RegisterFile,
    state: &super::super::EvaluationState,
    item_bound: u16,
    effects: &mut Vec<ProgramEffect>,
) -> Result<(), EvaluationError> {
    if matches!(
        kind,
        ActionKind::CreateContinuousEffect
            | ActionKind::EntryContinuousEffect
            | ActionKind::AttachmentContinuousEffect
    ) {
        evaluate(
            kind,
            queries,
            inputs,
            registers,
            &state.captures,
            &state.invalid_captures,
            effects,
        )
    } else {
        let (captures, invalid) = first_creation(&state.captures, &state.invalid_captures);
        let (mut captures, invalid) = scheduled_reference(kind, captures, invalid);
        if captures.values().any(|value| !travels(queries, value)) {
            captures.to_mut().retain(|_, value| travels(queries, value));
        }
        super::evaluate(
            kind, inputs, registers, &captures, &invalid, item_bound, effects,
        )
    }
}

/// A created effect records its controller, so the value that bound "you"
/// for this program does not travel with it (rule 603.7e). A created effect
/// cannot store a player, and any other player still refuses there.
fn travels(queries: &dyn RuntimeQueries, value: &RuntimeValue) -> bool {
    !matches!(value, RuntimeValue::Player(player)
        if queries.resolving_controller() == Some(*player))
}

/// The captures of the later continuous creations belong to no other action.
/// An illegal target of one of them must not stop a later action, and their
/// values must not travel with a scheduled program (rule 608.2b).
fn first_creation<'a>(
    captures: &'a BTreeMap<u16, RuntimeValue>,
    invalid: &'a BTreeSet<u16>,
) -> (Cow<'a, BTreeMap<u16, RuntimeValue>>, Cow<'a, BTreeSet<u16>>) {
    let first = |tag: &u16| continuous_group(*tag) == 0;
    let captures = if captures.keys().all(first) {
        Cow::Borrowed(captures)
    } else {
        Cow::Owned(
            captures
                .iter()
                .filter(|(tag, _)| first(tag))
                .map(|(tag, value)| (*tag, value.clone()))
                .collect(),
        )
    };
    let invalid = if invalid.iter().all(first) {
        Cow::Borrowed(invalid)
    } else {
        Cow::Owned(invalid.iter().copied().filter(|tag| first(tag)).collect())
    };
    (captures, invalid)
}

/// A scheduled program receives only the object that its creation captured,
/// when the program captured one for it. No other action receives that object
/// (rule 603.7c). A created ability that keeps values of its creator by their
/// tags also receives nothing else: its body reads no result of another
/// instruction, such as who won a clash, and an illegal target of another
/// instruction does not stop its creation (rule 608.2b). A creation whose
/// program also creates a different ability names its payload, and
/// `delayed_trigger` has the rule for it.
fn scheduled_reference<'a>(
    kind: ActionKind,
    captures: Cow<'a, BTreeMap<u16, RuntimeValue>>,
    invalid: Cow<'a, BTreeSet<u16>>,
) -> (Cow<'a, BTreeMap<u16, RuntimeValue>>, Cow<'a, BTreeSet<u16>>) {
    let reference = |tag: &u16| *tag == vizier_rules::SCHEDULED_REFERENCE_CAPTURE;
    let kept = |tag: &u16| vizier_rules::kept_by_created_ability(*tag);
    let (referred, keeps) = {
        let tags = || captures.keys().chain(invalid.iter());
        (tags().any(reference), tags().any(kept))
    };
    if !referred && !keeps {
        return (captures, invalid);
    }
    let creates = kind == ActionKind::CreateDelayedTriggeredAbility;
    let schedules = creates || kind == ActionKind::ScheduleProgram;
    let alone = referred || creates && keeps;
    let takes = |tag: &u16| {
        if kept(tag) {
            creates
        } else {
            !alone || reference(tag) == schedules
        }
    };
    let captures = captures
        .iter()
        .filter(|(tag, _)| takes(tag))
        .map(|(tag, value)| (*tag, value.clone()))
        .collect();
    let invalid = invalid.iter().filter(|tag| takes(tag)).copied().collect();
    (Cow::Owned(captures), Cow::Owned(invalid))
}

/// The creation that keeps a value of its creator takes no result of another
/// instruction, and an illegal target of one does not stop it (rules 603.7c
/// and 608.2b). Every other action still takes the other values.
#[cfg(test)]
#[test]
fn a_creation_that_keeps_a_value_takes_no_other_capture() {
    use vizier_rules::{
        CLASH_WIN_CAPTURE, KEPT_NUMBER_CAPTURE, KEPT_OBJECT_CAPTURE, KEPT_PLAYER_CAPTURE,
        SCHEDULED_REFERENCE_CAPTURE,
    };

    const OTHER: u16 = 7;
    const ILLEGAL: u16 = 8;
    let create = ActionKind::CreateDelayedTriggeredAbility;
    let schedule = ActionKind::ScheduleProgram;
    let taken = |kind, captured: &[u16], illegal: &[u16]| {
        let value = |tag: &u16| (*tag, RuntimeValue::Bool(true));
        let captures = captured.iter().map(value).collect();
        let invalid = illegal.iter().copied().collect();
        let (captures, invalid) =
            scheduled_reference(kind, Cow::Borrowed(&captures), Cow::Borrowed(&invalid));
        (
            captures.keys().copied().collect::<Vec<_>>(),
            invalid.iter().copied().collect::<Vec<_>>(),
        )
    };
    for kept in [
        KEPT_OBJECT_CAPTURE,
        KEPT_PLAYER_CAPTURE,
        KEPT_NUMBER_CAPTURE,
    ] {
        let captured = [OTHER, CLASH_WIN_CAPTURE, kept];
        assert_eq!(taken(create, &captured, &[ILLEGAL]), (vec![kept], vec![]));
        assert_eq!(
            taken(schedule, &captured, &[ILLEGAL]),
            (vec![OTHER, CLASH_WIN_CAPTURE], vec![ILLEGAL])
        );
        // The player whose next turn the ability waits for stays beside it.
        assert_eq!(
            taken(create, &[kept, SCHEDULED_REFERENCE_CAPTURE, OTHER], &[]),
            (vec![kept, SCHEDULED_REFERENCE_CAPTURE], vec![])
        );
        // An illegal target that the ability itself keeps does stop it.
        assert_eq!(taken(create, &[OTHER], &[kept]), (vec![], vec![kept]));
    }
    for kind in [create, schedule] {
        assert_eq!(
            taken(kind, &[OTHER], &[ILLEGAL]),
            (vec![OTHER], vec![ILLEGAL])
        );
    }
}

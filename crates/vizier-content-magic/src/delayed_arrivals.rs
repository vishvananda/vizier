//! A delayed ability over a set of objects that its creating program holds,
//! such as the cards that an earlier move exiled (rules 603.7 and 603.7c).
//!
//! The creator captures the set and schedules the linked ability. The ability
//! takes the set as its one object input, and its program first drops the
//! objects that left the zone that they were in (rule 400.7). The work of each
//! question is linear in the programs that it reads.
#![forbid(clippy::wildcard_enum_match_arm)]
use crate::{
    AbilityDefinition, AbilityKind, AbilityLinkRole, DefinitionCatalog, ProgramId,
    TriggerEventKind, TriggerStep, TriggerSubject,
};
use vizier_rules::{
    ActionKind, Operation, Program, ProgramKind, SCHEDULED_SET_CAPTURE, ScheduleBoundaryKind,
    ValueType,
};

/// The schedule of a program that captures a set for one later ability.
#[must_use]
pub fn schedule(program: &Program) -> Option<ScheduleBoundaryKind> {
    if schedules_exile_return(program) {
        return Some(ScheduleBoundaryKind::any(vizier_rules::ScheduleStep::End));
    }
    let boundary = schedule_with_capture(program, SCHEDULED_SET_CAPTURE)?;
    if boundary.step == vizier_rules::ScheduleStep::CapturedPlayerNextTurnEnd
        && !has_turn_player(program, boundary)
    {
        return None;
    }
    Some(boundary)
}

/// This replacement registers its payload only when a graveyard move
/// is actually replaced, once for each event destination.
#[must_use]
pub fn schedules_exile_return(program: &Program) -> bool {
    program.kind == ProgramKind::Resolution
        && matches!(program.operations.as_slice(), [
            Operation::AsTarget { out: target, input: player },
            Operation::ConstDuration { out: duration, value: vizier_rules::DurationKind::UntilEndOfTurn },
            Operation::ConstCapturedRule {
                out: rule,
                value: vizier_rules::CapturedRuleKind::ExileControlledPermanentsUntilEndStep,
            },
            Operation::ApplyAction {
                kind: ActionKind::CreateRuleEffect,
                inputs,
                continuation_slot: None,
                item_bound: 1,
            },
            Operation::Return,
        ] if player.value_type == ValueType::Player && program.parameters.contains(player)
            && inputs.as_slice() == [*rule, *target, *duration])
}

/// A waiting registration admits a player in addition to its objects only
/// when this schedule writes a player target immediately before it.
fn has_turn_player(program: &Program, boundary: ScheduleBoundaryKind) -> bool {
    use vizier_rules::SCHEDULED_TURN_PLAYER_CAPTURE;
    program.operations.windows(4).any(|ops| {
        matches!(ops, [
            Operation::AsTarget { out: target, input: player },
            Operation::Capture { capture_tag: SCHEDULED_TURN_PLAYER_CAPTURE, value },
            Operation::ConstScheduleBoundary { out: when, value: timing },
            Operation::ApplyAction {
                kind: ActionKind::ScheduleProgram,
                inputs,
                continuation_slot: None,
                item_bound: 1,
            },
        ] if player.value_type == ValueType::Player
            && target.value_type == ValueType::Target
            && target == value
            && *timing == boundary
            && matches!(inputs.as_slice(), [ability, operand]
                if ability.value_type == ValueType::Ability && operand == when))
    })
}

/// The boundary of a schedule that captures objects created by its producer.
#[must_use]
pub fn created_schedule(program: &Program) -> Option<ScheduleBoundaryKind> {
    schedule_with_capture(program, vizier_rules::CREATED_OBJECTS_CAPTURE)
}

fn schedule_with_capture(program: &Program, expected_capture: u16) -> Option<ScheduleBoundaryKind> {
    let mut captured = false;
    let mut boundaries = Vec::new();
    let mut scheduled = Vec::new();
    let mut pending = vec![program.operations.as_slice()];
    while let Some(operations) = pending.pop() {
        for operation in operations {
            if let Operation::Capture { capture_tag, .. } = operation
                && *capture_tag == expected_capture
            {
                captured = true;
            }
            if let Operation::ConstScheduleBoundary { out, value } = operation {
                boundaries.push((*out, *value));
            }
            if let Operation::ApplyAction {
                kind: ActionKind::ScheduleProgram,
                inputs,
                ..
            } = operation
                && let [_, when] = inputs.as_slice()
            {
                scheduled.push(*when);
            }
            pending.extend(vizier_rules::register_flow::blocks(operation));
        }
    }
    let [when] = scheduled.as_slice() else {
        return None;
    };
    captured
        .then(|| {
            boundaries
                .iter()
                .find_map(|(out, value)| (out == when).then_some(*value))
        })
        .flatten()
}

/// Whether the parameters of a payload can be bound when the set is all that
/// its creator gave it: one object set, and besides it only values that the
/// ability itself states. The exact source Ring-bearer payload also reads the
/// delayed ability's source incarnation.
#[must_use]
pub fn payload(program: &Program) -> bool {
    // This exact payload also reads the delayed ability's source incarnation.
    // Arbitrary object parameters are not admitted by the general rule below.
    if crate::is_captured_set_exile_unless_source_ring_bearer(program) {
        return true;
    }
    let mut sets = 0_usize;
    for parameter in &program.parameters {
        if parameter.value_type == ValueType::ObjectSet {
            sets += 1;
        } else if !matches!(
            parameter.value_type,
            ValueType::Player | ValueType::Ability | ValueType::Definition
        ) {
            return false;
        }
    }
    // The running totals of its own resolution take nothing from the
    // creator.
    sets == 1
        && program.kind == ProgramKind::TriggerResolution
        && program
            .captures
            .iter()
            .all(|capture| vizier_rules::performed_total_capture(capture.tag))
}

/// The program that captures the set of the delayed ability `child`.
#[must_use]
pub fn producer(catalog: &DefinitionCatalog, child: &AbilityDefinition) -> Option<ProgramId> {
    let trigger = child.trigger.as_ref()?;
    let pair = child
        .link
        .filter(|link| link.role == AbilityLinkRole::Pair)?;
    if child.kind != AbilityKind::Triggered
        || trigger.event != TriggerEventKind::StepOrPhase
        || trigger.subject != TriggerSubject::Any
        || !trigger.additional_events.is_empty()
        || !trigger.captures.is_empty()
        || !child.targets.is_empty()
        || !payload(catalog.program(child.programs.resolution?)?)
    {
        return None;
    }
    let source = catalog
        .ability(catalog.linked_ability_with_role(child.id, AbilityLinkRole::LinkedReference)?)?;
    if source.owner != child.owner
        || source.link?.group != pair.group
        || catalog.linked_ability_pair(source.id) != Some(child.id)
    {
        return None;
    }
    // A mode of a modal ability runs its own program.
    source
        .programs
        .resolution
        .into_iter()
        .chain(
            source
                .mode_choice
                .iter()
                .flat_map(|choice| choice.modes.iter().map(|mode| mode.program)),
        )
        .find(|id| {
            catalog
                .program(*id)
                .and_then(schedule)
                .is_some_and(|boundary| trigger.step == Some(TriggerStep::from(boundary.step)))
        })
}

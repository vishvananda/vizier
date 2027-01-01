//! A delayed trigger may consume a public number of arrivals (603.7c).
//! Its creator compares the movement totals immediately before and after
//! one return to hand. No references into that hand pass to the trigger.
#![forbid(clippy::wildcard_enum_match_arm)]

use crate::{
    AbilityDefinition, AbilityKind, AbilityLinkRole, DefinitionCatalog, ProgramId,
    TriggerEventKind, TriggerStep, TriggerSubject,
};
use vizier_rules::{
    ActionKind, Operation, PERFORMED_HAND_ARRIVALS_CAPTURE, Program, ProgramKind, ProposalKind,
    RegionKind, Register, SCHEDULED_REFERENCE_CAPTURE, ScheduleBoundaryKind, ValueType,
};

/// The hand destination of a single move or a simultaneous set of moves.
fn return_to_hand(prefix: &[Operation], movement: &Operation) -> bool {
    if let Operation::Simultaneous { operations, .. } = movement {
        let [Operation::ForEach { operations, .. }] = operations.as_slice() else {
            return false;
        };
        let Some((last, before)) = operations.split_last() else {
            return false;
        };
        return before.iter().all(vizier_rules::choice_prefix::read_only)
            && direct_return(before, last);
    }
    direct_return(prefix, movement)
}

fn direct_return(prefix: &[Operation], movement: &Operation) -> bool {
    let Operation::ProposeEvent {
        kind: ProposalKind::ZoneMove,
        inputs,
    } = movement
    else {
        return false;
    };
    matches!((prefix.last(), inputs.as_slice()), (
        Some(Operation::ResolveRegion { out, kind: RegionKind::Hand, owner: Some(_) }),
        [_, region, _]
    ) if out == region)
}

/// A value may leave the resolving program only with a proven origin.
/// The difference uses the same movement total on both sides.
#[must_use]
pub fn hand_count(operations: &[Operation]) -> Option<Register> {
    let [
        prefix @ ..,
        Operation::LoadCapture {
            capture_tag: PERFORMED_HAND_ARRIVALS_CAPTURE,
            out: before,
        },
        movement,
        Operation::LoadCapture {
            capture_tag: PERFORMED_HAND_ARRIVALS_CAPTURE,
            out: after,
        },
        Operation::CheckedSubtract { out, left, right },
    ] = operations
    else {
        return None;
    };
    (before == right
        && after == left
        && before != after
        && out.value_type == ValueType::Int
        && return_to_hand(prefix, movement))
    .then_some(*out)
}

/// A linear spell schedules its linked payload with exactly this number.
#[must_use]
pub fn schedule(program: &Program) -> Option<ScheduleBoundaryKind> {
    if program.kind != ProgramKind::Resolution {
        return None;
    }
    let [
        prefix @ ..,
        Operation::Capture {
            capture_tag: SCHEDULED_REFERENCE_CAPTURE,
            value,
        },
        Operation::ConstScheduleBoundary {
            out,
            value: boundary,
        },
        Operation::ApplyAction {
            kind: ActionKind::ScheduleProgram,
            inputs,
            continuation_slot: None,
            item_bound: 1,
        },
        Operation::Return,
    ] = program.operations.as_slice()
    else {
        return None;
    };
    let [ability, when] = inputs.as_slice() else {
        return None;
    };
    let declared = |tag| {
        program.captures.iter().any(|capture| {
            capture.tag == tag
                && capture.kind == vizier_rules::CaptureKind::ChosenValue
                && capture.value_type == ValueType::Int
        })
    };
    (when == out
        && declared(PERFORMED_HAND_ARRIVALS_CAPTURE)
        && declared(SCHEDULED_REFERENCE_CAPTURE)
        && ability.value_type == ValueType::Ability
        && program.parameters.contains(ability)
        && hand_count(prefix) == Some(*value))
    .then_some(*boundary)
}

/// The number parameter is used as the token amount. Its definition and
/// controller must come from the triggered ability itself.
#[must_use]
pub fn payload(program: &Program) -> bool {
    let [
        Operation::ProposeEvent {
            kind: ProposalKind::CreateToken,
            inputs,
        },
        Operation::Return,
    ] = program.operations.as_slice()
    else {
        return false;
    };
    program.kind == ProgramKind::TriggerResolution
        && program.captures.is_empty()
        && program.parameters.len() == 3
        && inputs
            .iter()
            .all(|input| program.parameters.contains(input))
        && matches!(inputs.as_slice(), [recipe, player, amount]
            if recipe.value_type == ValueType::Definition
                && player.value_type == ValueType::Player
                && amount.value_type == ValueType::Int)
}

/// Verify both sides of the catalog link. A casting branch can register
/// from its own program. A waiting trigger also names that exact program.
#[must_use]
pub fn producer(
    catalog: &DefinitionCatalog,
    child: &AbilityDefinition,
    provenance: Option<ProgramId>,
) -> Option<ScheduleBoundaryKind> {
    let trigger = child.trigger.as_ref()?;
    let link = child.link?;
    if link.role != AbilityLinkRole::Pair
        || catalog.ability(child.id) != Some(child)
        || child.kind != AbilityKind::Triggered
        || trigger.event != TriggerEventKind::StepOrPhase
        || trigger.subject != TriggerSubject::Any
        || !trigger.captures.is_empty()
        || !trigger.additional_events.is_empty()
        || !child.targets.is_empty()
        || child.token_definitions.len() != 1
        || child
            .token_definitions
            .iter()
            .any(|definition| catalog.token(*definition).is_none())
        || !payload(catalog.program(child.programs.resolution?)?)
    {
        return None;
    }
    let source = catalog
        .ability(catalog.linked_ability_with_role(child.id, AbilityLinkRole::LinkedReference)?)?;
    if source.owner != child.owner
        || source.kind != AbilityKind::Spell
        || source.link?.group != link.group
        || catalog.linked_ability_pair(source.id) != Some(child.id)
    {
        return None;
    }
    let modes = source
        .mode_choice
        .iter()
        .flat_map(|choice| choice.modes.iter().map(|mode| mode.program));
    source
        .programs
        .resolution
        .into_iter()
        .chain(modes)
        .filter(|id| provenance.is_none_or(|actual| actual == *id))
        .filter_map(|id| schedule(catalog.program(id)?))
        .find(|boundary| trigger.step == Some(TriggerStep::from(boundary.step)))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn arrival_count_binds_the_bracketed_hand_move_only() {
        let player = Register::new(0, ValueType::Player);
        let target = Register::new(1, ValueType::Target);
        let hand = Register::new(2, ValueType::Region);
        let before = Register::new(3, ValueType::Int);
        let after = Register::new(4, ValueType::Int);
        let difference = Register::new(5, ValueType::Int);
        let receipt = |destination, capture_tag, left, right| {
            [
                Operation::ResolveRegion {
                    out: hand,
                    kind: destination,
                    owner: Some(player),
                },
                Operation::LoadCapture {
                    capture_tag: PERFORMED_HAND_ARRIVALS_CAPTURE,
                    out: before,
                },
                Operation::ProposeEvent {
                    kind: ProposalKind::ZoneMove,
                    inputs: vec![target, hand, player],
                },
                Operation::LoadCapture {
                    capture_tag,
                    out: after,
                },
                Operation::CheckedSubtract {
                    out: difference,
                    left,
                    right,
                },
            ]
        };
        let hand_tag = PERFORMED_HAND_ARRIVALS_CAPTURE;
        assert_eq!(
            hand_count(&receipt(RegionKind::Hand, hand_tag, after, before)),
            Some(difference)
        );
        assert!(hand_count(&receipt(RegionKind::Hand, hand_tag, before, after)).is_none());
        assert!(hand_count(&receipt(RegionKind::Exile, hand_tag, after, before)).is_none());
        assert!(
            hand_count(&receipt(
                RegionKind::Hand,
                vizier_rules::PERFORMED_DRAWS_CAPTURE,
                after,
                before,
            ))
            .is_none()
        );
    }
}

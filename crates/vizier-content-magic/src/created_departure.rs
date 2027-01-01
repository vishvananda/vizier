//! A creation receipt retained by one delayed trigger that watches its
//! source leave the battlefield (rules 603.7a, 603.7c and 603.7e).
#![forbid(clippy::wildcard_enum_match_arm)]

use crate::{
    AbilityDefinition, AbilityKind, AbilityLinkRole, AbilityZone, DefinitionCatalog, ProgramId,
    TriggerControllerScope, TriggerEventKind, TriggerSubject, ZoneChangeReasonFilter,
};
use vizier_rules::{
    ActionKind, CREATED_OBJECTS_CAPTURE, CaptureKind, CaptureSpec, DurationKind, Operation,
    Program, ProgramKind, ProposalKind, ValueType,
};

/// The action binds its own ability and source, and the set comes directly
/// from a creation in this frame. Its size is the committed receipt's size.
#[must_use]
pub fn registers(program: &Program) -> bool {
    let [
        ..,
        Operation::ProposeEventWithResult {
            out,
            kind: ProposalKind::CreateToken | ProposalKind::CreateTokenCopy,
            ..
        },
        Operation::Capture {
            capture_tag: CREATED_OBJECTS_CAPTURE,
            value,
        },
        Operation::AsTarget {
            out: watched,
            input: source,
        },
        Operation::ConstDuration {
            out: duration,
            value: DurationKind::Permanent,
        },
        Operation::ApplyAction {
            kind: ActionKind::CreateDelayedTriggeredAbility,
            inputs,
            continuation_slot: None,
            item_bound: 1,
        },
        Operation::Return,
    ] = program.operations.as_slice()
    else {
        return false;
    };
    let [ability, subject, window] = inputs.as_slice() else {
        return false;
    };
    let marker = crate::token_copy_program::EXPLICIT_SOURCE;
    program.kind == ProgramKind::TriggerResolution
        && program.captures
            == [
                marker,
                CaptureSpec {
                    tag: CREATED_OBJECTS_CAPTURE,
                    kind: CaptureKind::ChosenValue,
                    value_type: ValueType::ObjectSet,
                },
            ]
        && program.operations.iter().any(|op| {
            matches!(op, Operation::Capture { capture_tag, value }
                if *capture_tag == marker.tag && value == source)
        })
        && out == value
        && out.value_type == ValueType::ObjectSet
        && subject == watched
        && watched.value_type == ValueType::Target
        && window == duration
        && duration.value_type == ValueType::Duration
        && source.value_type == ValueType::Object
        && ability.value_type == ValueType::Ability
        && program.parameters.contains(source)
        && program.parameters.contains(ability)
}

/// Only a paired source-departure observation owns the variable-length
/// object captures. It takes no additional values from the zone change.
#[must_use]
pub fn producer(catalog: &DefinitionCatalog, child: &AbilityDefinition) -> Option<ProgramId> {
    let pair = child
        .link
        .filter(|link| link.role == AbilityLinkRole::Pair)?;
    let trigger = child.trigger.as_ref()?;
    if trigger.event != TriggerEventKind::ZoneChange
        || trigger.subject != TriggerSubject::Any
        || trigger.from_zone != Some(AbilityZone::Battlefield)
        || trigger.to_zone.is_some()
        || trigger.zone_change_reason != ZoneChangeReasonFilter::Any
        || trigger.controller_scope != TriggerControllerScope::Any
        || trigger.step.is_some()
        || trigger.exclude_source
        || trigger.object_filter.is_some()
        || trigger.condition_program.is_some()
        || trigger.observation_condition.is_some()
        || trigger.intervening_condition.is_some()
        || !trigger.additional_events.is_empty()
        || !trigger.captures.is_empty()
        || child.kind != AbilityKind::Triggered
        || !child.targets.is_empty()
        || child.mode_choice.is_some()
    {
        return None;
    }
    let source = catalog
        .ability(catalog.linked_ability_with_role(child.id, AbilityLinkRole::LinkedReference)?)?;
    let program = source.programs.resolution?;
    (source.kind == AbilityKind::Triggered
        && source.owner == child.owner
        && source.link?.group == pair.group
        && catalog.linked_ability_pair(source.id) == Some(child.id)
        && source.targets.is_empty()
        && source.mode_choice.is_none()
        && registers(catalog.program(program)?)
        && catalog.program(child.programs.resolution?)? == &crate::captured_set_exile_program()
        && catalog.ability(child.id) == Some(child))
    .then_some(program)
}

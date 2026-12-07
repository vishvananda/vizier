//! Reconstruct Kaya's attached permanent return trigger from typed fields.

use super::token::{RulesTextErrorKind, RulesTextToken};
use crate::{
    AbilityDefinition, AbilityKind, AbilitySource, AbilityZone, DefinitionCatalog,
    TriggerControllerScope, TriggerEventKind, TriggerSubject, ZoneChangeReasonFilter,
};
use std::collections::BTreeSet;
use vizier_rules::{
    Capability, Operation, ProgramKind, ProposalKind, RegionKind, Register, ValueType,
};

pub(super) fn render(
    catalog: &DefinitionCatalog,
    _face: AbilitySource<'_>,
    ability: &AbilityDefinition,
) -> Result<Vec<RulesTextToken>, RulesTextErrorKind> {
    let invalid = || RulesTextErrorKind::InvalidProgramShape("attached permanent return");
    let trigger = ability.trigger.as_ref().ok_or_else(invalid)?;
    if ability.kind != AbilityKind::Triggered
        || ability.activation.is_some()
        || ability.active_zones.zones != [AbilityZone::Battlefield]
        || !ability.targets.is_empty()
        || ability
            .traits
            .contains(&crate::AbilityTrait::OptionalResolution)
        || trigger.event != TriggerEventKind::ZoneChange
        || trigger.from_zone != Some(AbilityZone::Battlefield)
        || trigger.to_zone.is_some()
        || trigger.zone_change_reason != ZoneChangeReasonFilter::DiesOrExiled
        || trigger.object_filter.is_some()
        || trigger.subject != TriggerSubject::AttachedObject
        || trigger.controller_scope != TriggerControllerScope::Any
        || trigger.captures != [crate::TriggerCapture::ZoneChangeSuccessor]
        || trigger.condition_program.is_some()
        || trigger.exclude_source
        || !trigger.additional_events.is_empty()
        || trigger.observation_condition.is_some()
        || trigger.intervening_condition.is_some()
        || trigger.step.is_some()
        || trigger.source_tap_condition != crate::SourceTapCondition::Any
        || trigger.activation_cost_filter != crate::TriggerActivationCostFilter::Any
        || trigger.activation_kind_filter != crate::TriggerActivationKindFilter::Any
        || ability.programs.condition.is_some()
        || ability.resolution_payment.is_some()
        || ability.resolution_object_choice.is_some()
    {
        return Err(invalid());
    }
    validate_resolution(catalog, ability)?;
    Ok(vec![RulesTextToken::Text(
        "When enchanted permanent dies or is put into exile, return that card to the battlefield under your control."
            .to_owned(),
    )])
}

fn validate_resolution(
    catalog: &DefinitionCatalog,
    ability: &AbilityDefinition,
) -> Result<(), RulesTextErrorKind> {
    let invalid = || RulesTextErrorKind::InvalidProgramShape("attached permanent return program");
    let program = ability
        .programs
        .resolution
        .and_then(|id| catalog.program(id))
        .ok_or_else(invalid)?;
    let [object, controller] = program.parameters.as_slice() else {
        return Err(invalid());
    };
    let target = Register::new(3, ValueType::Target);
    let battlefield = Register::new(4, ValueType::Region);
    if program.kind != ProgramKind::TriggerResolution
        || object.value_type != ValueType::Object
        || controller.value_type != ValueType::Player
        || !program.captures.is_empty()
        || program.required_capabilities
            != BTreeSet::from([Capability::RegionQuery, Capability::ZoneMoveProposal])
        || !matches!(
            program.operations.as_slice(),
            [
                Operation::AsTarget {
                    out: as_target,
                    input,
                },
                Operation::ResolveRegion {
                    out: resolved,
                    kind: RegionKind::Battlefield,
                    owner: None,
                },
                Operation::ProposeEvent {
                    kind: ProposalKind::ZoneMove,
                    inputs: movement,
                },
                Operation::Return,
            ] if *as_target == target
                && input == object
                && *resolved == battlefield
                && movement.as_slice() == [target, battlefield, *controller]
        )
    {
        return Err(invalid());
    }
    Ok(())
}

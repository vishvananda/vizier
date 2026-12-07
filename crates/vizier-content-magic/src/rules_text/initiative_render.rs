//! Decode the initiative effect from its typed action and entry-trigger metadata.
use super::fragments::{TokenBuilder, source_subject};
use super::token::{RulesTextErrorKind, RulesTextToken};
use crate::{
    AbilityDefinition, AbilityKind, AbilitySource, AbilityZone, DefinitionCatalog,
    SourceTapCondition, TriggerControllerScope, TriggerEventKind, TriggerSubject,
};
use vizier_rules::{ActionKind, Operation, ProgramKind, ValueType};

pub(super) fn render(
    catalog: &DefinitionCatalog,
    face: AbilitySource<'_>,
    ability: &AbilityDefinition,
) -> Result<Vec<RulesTextToken>, RulesTextErrorKind> {
    let invalid = || RulesTextErrorKind::InvalidProgramShape("typed initiative entry trigger");
    let program = super::misc_render::resolution_program(catalog, ability)?;
    let [
        Operation::ConstInt {
            out: designation,
            value: 1,
        },
        Operation::ApplyAction {
            kind: ActionKind::TakeExclusiveDesignation,
            inputs,
            continuation_slot: None,
            item_bound: 1,
        },
        Operation::Return,
    ] = program.operations.as_slice()
    else {
        return Err(invalid());
    };
    let [player, designation_input] = inputs.as_slice() else {
        return Err(invalid());
    };
    let trigger = ability.trigger.as_ref().ok_or_else(invalid)?;
    if ability.kind != AbilityKind::Triggered
        || program.kind != ProgramKind::TriggerResolution
        || player.value_type != ValueType::Player
        || designation.value_type != ValueType::Int
        || designation != designation_input
        || program.parameters.as_slice() != [*player]
        || !program.captures.is_empty()
        || !ability.targets.is_empty()
        || ability.mode_choice.is_some()
        || ability.active_zones.zones != [AbilityZone::Battlefield]
        || ability.activation.is_some()
        || ability.resolution_payment.is_some()
        || ability.resolution_sacrifice.is_some()
        || trigger.event != TriggerEventKind::ZoneChange
        || trigger.subject != TriggerSubject::Source
        || trigger.from_zone.is_some()
        || trigger.to_zone != Some(AbilityZone::Battlefield)
        || trigger.object_filter.is_some()
        || trigger.controller_scope != TriggerControllerScope::Any
        || trigger.exclude_source
        || trigger.intervening_condition.is_some()
        || trigger.observation_condition.is_some()
        || trigger.source_tap_condition != SourceTapCondition::Any
        || trigger.step.is_some()
        || trigger.condition_program.is_some()
        || !trigger.captures.is_empty()
        || trigger.zone_change_reason != crate::ZoneChangeReasonFilter::Any
        || trigger.activation_cost_filter != crate::TriggerActivationCostFilter::Any
        || trigger.activation_kind_filter != crate::TriggerActivationKindFilter::Any
        || !trigger.additional_events.is_empty()
    {
        return Err(invalid());
    }
    let mut output = TokenBuilder::default();
    output.text("When ");
    output.extend(source_subject(catalog, face, ability, false));
    output.text(" enters, you take the initiative.");
    Ok(output.finish())
}

//! Shared structural contract for a source entry/leave trigger.
use crate::{
    AbilityDefinition, AbilityKind, AbilityZone, DefinitionCatalog, TriggerControllerScope,
    TriggerEventKind, TriggerSubject,
};
pub(crate) fn valid(
    catalog: &DefinitionCatalog,
    ability: &AbilityDefinition,
    entry: bool,
    program: &vizier_rules::Program,
    targets: usize,
) -> bool {
    let Some(trigger) = &ability.trigger else {
        return false;
    };
    ability.kind == AbilityKind::Triggered
        && ability.active_zones.zones == [AbilityZone::Battlefield]
        && ability.activation.is_none()
        && ability.targets.len() == targets
        && ability.captures.is_empty()
        && ability.resolution_payment.is_none()
        && ability.resolution_sacrifice.is_none()
        && ability.resolution_number_choice.is_none()
        && ability.mode_choice.is_none()
        && trigger.event == TriggerEventKind::ZoneChange
        && trigger.additional_events.is_empty()
        && trigger.from_zone == (!entry).then_some(AbilityZone::Battlefield)
        && trigger.to_zone == entry.then_some(AbilityZone::Battlefield)
        && trigger.subject == TriggerSubject::Source
        && trigger.controller_scope == TriggerControllerScope::Any
        && trigger.step.is_none()
        && trigger.condition_program.is_none()
        && trigger.intervening_condition.is_none()
        && trigger.observation_condition.is_none()
        && trigger.object_filter.is_none()
        && !trigger.exclude_source
        && trigger.captures.is_empty()
        && trigger.source_tap_condition == crate::SourceTapCondition::Any
        && trigger.activation_cost_filter == crate::TriggerActivationCostFilter::Any
        && trigger.activation_kind_filter == crate::TriggerActivationKindFilter::Any
        && trigger.zone_change_reason == crate::ZoneChangeReasonFilter::Any
        && ability
            .programs
            .resolution
            .and_then(|id| catalog.program(id))
            == Some(program)
}

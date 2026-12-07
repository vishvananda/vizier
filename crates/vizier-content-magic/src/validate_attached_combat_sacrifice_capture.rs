//! The damaged player is captured for an attached-creature damage sacrifice.
use crate::{
    AbilityDefinition, DefinitionCatalog, ResolutionSacrificeChooser, ResolutionSacrificeOutcome,
    TargetPredicate, TriggerCapture, TriggerControllerScope, TriggerDefinition, TriggerEventKind,
    TriggerPlayer, TriggerSubject,
};
use vizier_rules::{Operation, ProgramKind};

pub(super) fn valid(
    ability: &AbilityDefinition,
    catalog: &DefinitionCatalog,
    trigger: &TriggerDefinition,
) -> bool {
    let Some(sacrifice) = ability.resolution_sacrifice.as_ref() else {
        return false;
    };
    let Some(program) = ability
        .programs
        .resolution
        .and_then(|id| catalog.program(id))
    else {
        return false;
    };
    trigger.event == TriggerEventKind::Damage
        && trigger.additional_events.is_empty()
        && trigger.step.is_none()
        && trigger.source_tap_condition == crate::SourceTapCondition::Any
        && trigger.activation_cost_filter == crate::TriggerActivationCostFilter::Any
        && trigger.activation_kind_filter == crate::TriggerActivationKindFilter::Any
        && trigger.intervening_condition.is_none()
        && trigger.from_zone.is_none()
        && trigger.to_zone.is_none()
        && trigger.zone_change_reason == crate::ZoneChangeReasonFilter::Any
        && trigger.object_filter == Some(TargetPredicate::Player)
        && trigger.controller_scope == TriggerControllerScope::Any
        && !trigger.exclude_source
        && trigger.subject == TriggerSubject::AttachedCombatDamageRecipient
        && trigger.captures == [TriggerCapture::DefendingPlayer]
        && trigger.observation_condition.is_none()
        && sacrifice.controller == TriggerPlayer::DefendingPlayer
        && sacrifice.chooser == ResolutionSacrificeChooser::Controller
        && sacrifice.effect_on == ResolutionSacrificeOutcome::Sacrificed
        && !sacrifice.exclude_source
        && !sacrifice.source_only
        && sacrifice.minimum == 1
        && program.kind == ProgramKind::TriggerResolution
        && program.parameters.is_empty()
        && program.captures.is_empty()
        && program.operations.as_slice() == [Operation::Return]
}

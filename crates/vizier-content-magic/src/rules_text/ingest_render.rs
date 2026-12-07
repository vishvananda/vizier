//! Reconstruct Ingest only from its exact typed trigger and shared zone move.
use super::super::fragments::TokenBuilder;
use super::super::{RulesTextErrorKind, RulesTextToken};
use crate::{
    AbilityDefinition, AbilityKind, AbilitySource, AbilityZone, DefinitionCatalog,
    SourceTapCondition, TargetPredicate, TriggerControllerScope, TriggerEventKind, TriggerSubject,
};

pub(super) fn render(
    catalog: &DefinitionCatalog,
    _face: AbilitySource<'_>,
    ability: &AbilityDefinition,
) -> Result<Vec<RulesTextToken>, RulesTextErrorKind> {
    let invalid = || RulesTextErrorKind::InvalidProgramShape("ingest");
    let trigger = ability.trigger.as_ref().ok_or_else(invalid)?;
    if ability.kind != AbilityKind::Triggered
        || ability.active_zones.zones != [AbilityZone::Battlefield]
        || ability.activation.is_some()
        || ability.mode_choice.is_some()
        || !ability.targets.is_empty()
        || ability.resolution_payment.is_some()
        || ability.resolution_sacrifice.is_some()
        || trigger.event != TriggerEventKind::Damage
        || trigger.subject != TriggerSubject::SourceCombatDamage
        || trigger.object_filter != Some(TargetPredicate::Player)
        || trigger.controller_scope != TriggerControllerScope::Any
        || trigger.source_tap_condition != SourceTapCondition::Any
        || trigger.activation_cost_filter != crate::TriggerActivationCostFilter::Any
        || trigger.activation_kind_filter != crate::TriggerActivationKindFilter::Any
        || trigger.zone_change_reason != crate::ZoneChangeReasonFilter::Any
        || !trigger.additional_events.is_empty()
        || !trigger.captures.is_empty()
        || trigger.step.is_some()
        || trigger.condition_program.is_some()
        || trigger.intervening_condition.is_some()
        || trigger.observation_condition.is_some()
        || trigger.from_zone.is_some()
        || trigger.to_zone.is_some()
        || trigger.exclude_source
    {
        return Err(invalid());
    }
    let program = ability
        .programs
        .resolution
        .and_then(|id| catalog.program(id))
        .ok_or_else(invalid)?;
    if *program != crate::ingest_program::program() {
        return Err(invalid());
    }
    let mut out = TokenBuilder::default();
    out.text("Ingest (Whenever this creature deals combat damage to a player, that player exiles the top card of their library.)");
    Ok(out.finish())
}

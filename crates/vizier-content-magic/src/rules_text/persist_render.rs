//! Persist renders only the complete typed contract, including its entry counter.
use super::super::{RulesTextErrorKind, RulesTextToken};
use crate::{
    AbilityDefinition, AbilityKind, AbilitySource, AbilityZone, CounterKind, DefinitionCatalog,
    TriggerConditionDefinition, TriggerControllerScope, TriggerEventKind, TriggerSubject,
    ZoneChangeReasonFilter,
};

pub(super) fn render(
    catalog: &DefinitionCatalog,
    face: AbilitySource<'_>,
    ability: &AbilityDefinition,
) -> Result<Vec<RulesTextToken>, RulesTextErrorKind> {
    let invalid = || RulesTextErrorKind::InvalidProgramShape("persist typed contract");
    let trigger = ability.trigger.as_ref().ok_or_else(invalid)?;
    let counter = CounterKind::MinusOneMinusOne;
    if ability.kind != AbilityKind::Triggered
        || ability.activation.is_some()
        || ability.active_zones.zones != [AbilityZone::Battlefield]
        || !ability.targets.is_empty()
        || trigger.event != TriggerEventKind::ZoneChange
        || trigger.from_zone != Some(AbilityZone::Battlefield)
        || trigger.to_zone != Some(AbilityZone::Graveyard)
        || trigger.subject != TriggerSubject::Source
        || trigger.controller_scope != TriggerControllerScope::Any
        || trigger.zone_change_reason != ZoneChangeReasonFilter::Any
        || trigger.intervening_condition
            != Some(TriggerConditionDefinition::SourceHasNoCounter { counter })
        || trigger.captures != [crate::TriggerCapture::ZoneChangeSuccessor]
        || !trigger.additional_events.is_empty()
        || trigger.object_filter.is_some()
        || trigger.observation_condition.is_some()
        || trigger.exclude_source
        || trigger.step.is_some()
        || trigger.source_tap_condition != crate::SourceTapCondition::Any
        || trigger.activation_cost_filter != crate::TriggerActivationCostFilter::Any
        || trigger.activation_kind_filter != crate::TriggerActivationKindFilter::Any
        || trigger.condition_program.is_some()
        || ability.resolution_payment.is_some()
        || ability.resolution_object_choice.is_some()
    {
        return Err(invalid());
    }
    let program = catalog
        .program(ability.programs.resolution.ok_or_else(invalid)?)
        .ok_or_else(invalid)?;
    if *program != crate::return_with_counter::program(counter, 1) {
        return Err(invalid());
    }
    let departure = if catalog
        .registries
        .card_types
        .id_for("Creature")
        .is_some_and(|creature| face.type_line.card_types.contains(&creature))
    {
        "this creature dies"
    } else {
        "this permanent is put into a graveyard from the battlefield"
    };
    Ok(vec![RulesTextToken::Text(format!(
        "Persist (When {departure}, if it had no -1/-1 counters on it, return it to the battlefield under its owner's control with a -1/-1 counter on it.)"
    ))])
}

/// Compound source metadata distinguishes persist before an intrinsic keyword.
pub(in crate::rules_text) fn precedes_intrinsic(
    catalog: &DefinitionCatalog,
    ability: &AbilityDefinition,
    keywords: &[crate::KeywordAbilityId],
    first_intrinsic: usize,
) -> bool {
    ability.kind == AbilityKind::Triggered
        && catalog
            .registries
            .mechanics
            .get(ability.mechanic)
            .is_some_and(|entry| entry.external_id == "keyword.persist")
        && keywords
            .iter()
            .position(|id| {
                catalog
                    .registries
                    .keywords
                    .get(*id)
                    .is_some_and(|entry| entry.external_id == "Persist")
            })
            .is_some_and(|position| position < first_intrinsic)
}

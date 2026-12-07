//! Rules text for an Aura's upkeep counter threshold damage and destruction.

use super::super::token::{RulesTextErrorKind, RulesTextToken};
use crate::{
    AbilityDefinition, AbilityKind, AbilityTrait, AbilityZone, DefinitionCatalog,
    TriggerControllerScope, TriggerEventKind, TriggerStep, TriggerSubject,
};
use vizier_rules::Operation;

pub(super) fn render(
    catalog: &DefinitionCatalog,
    ability: &AbilityDefinition,
) -> Result<Vec<RulesTextToken>, RulesTextErrorKind> {
    let invalid = || RulesTextErrorKind::InvalidProgramShape("Aura upkeep counter threshold");
    let trigger = ability.trigger.as_deref().ok_or_else(invalid)?;
    if ability.kind != AbilityKind::Triggered
        || ability.activation.is_some()
        || ability.active_zones.zones.as_slice() != [AbilityZone::Battlefield]
        || !ability.traits.contains(&AbilityTrait::UsesAttachedObject)
        || trigger.event != TriggerEventKind::StepOrPhase
        || trigger.step != Some(TriggerStep::Upkeep)
        || trigger.controller_scope != TriggerControllerScope::SourceController
        || trigger.subject != TriggerSubject::AttachedObject
        || !trigger.additional_events.is_empty()
        || trigger.source_tap_condition != crate::SourceTapCondition::Any
        || trigger.activation_cost_filter != crate::TriggerActivationCostFilter::Any
        || trigger.activation_kind_filter != crate::TriggerActivationKindFilter::Any
        || trigger.from_zone.is_some()
        || trigger.to_zone.is_some()
        || trigger.object_filter.is_some()
        || trigger.exclude_source
        || !trigger.captures.is_empty()
        || trigger.zone_change_reason != crate::ZoneChangeReasonFilter::Any
        || trigger.condition_program.is_some()
        || trigger.intervening_condition.is_some()
        || trigger.observation_condition.is_some()
        || !ability.targets.is_empty()
        || ability.resolution_sacrifice.is_some()
        || ability.resolution_payment.is_some()
        || ability.resolution_object_choice.is_some()
    {
        return Err(invalid());
    }
    let program = ability
        .programs
        .resolution
        .and_then(|id| catalog.program(id))
        .ok_or_else(invalid)?;
    let Some(Operation::ConstInt { value, .. }) = program.operations.get(6) else {
        return Err(invalid());
    };
    let threshold = u32::try_from(*value).map_err(|_| invalid())?;
    if *program
        != crate::attached_counter_power_damage_destroy_program(
            crate::CounterKind::PlusOnePlusZero,
            1,
            threshold,
        )
    {
        return Err(invalid());
    }
    let count = super::super::vocabulary::cardinal_word(i64::from(threshold))
        .map_or_else(|| threshold.to_string(), str::to_owned);
    Ok(vec![RulesTextToken::Text(format!(
        "At the beginning of your upkeep, put a +1/+0 counter on enchanted creature. If that creature has {count} or more +1/+0 counters on it, it deals damage equal to its power to its controller, then destroy that creature and it can't be regenerated."
    ))])
}

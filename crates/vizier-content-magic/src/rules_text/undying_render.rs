//! Decode the complete undying contract before rendering its keyword.
use crate::{
    AbilityDefinition, AbilityKind, AbilitySource, AbilityZone, DefinitionCatalog, ReminderPolicy,
    RulesTextErrorKind, RulesTextToken, TriggerControllerScope, TriggerEventKind, TriggerSubject,
    ZoneChangeReasonFilter,
};

pub(super) fn render(
    catalog: &DefinitionCatalog,
    _face: AbilitySource<'_>,
    ability: &AbilityDefinition,
    reminder: ReminderPolicy,
) -> Result<Vec<RulesTextToken>, RulesTextErrorKind> {
    let invalid = || RulesTextErrorKind::InvalidProgramShape("undying typed contract");
    let trigger = ability.trigger.as_ref().ok_or_else(invalid)?;
    let creature = catalog
        .registries
        .card_types
        .id_for("Creature")
        .ok_or_else(invalid)?;
    if ability.kind != AbilityKind::Triggered
        || ability.active_zones.zones != [AbilityZone::Battlefield]
        || !ability.targets.is_empty()
        || ability.activation.is_some()
        || ability.resolution_payment.is_some()
        || ability.resolution_sacrifice.is_some()
        || trigger.event != TriggerEventKind::ZoneChange
        || !trigger.additional_events.is_empty()
        || trigger.from_zone != Some(AbilityZone::Battlefield)
        || trigger.to_zone != Some(AbilityZone::Graveyard)
        || trigger.subject != TriggerSubject::Source
        || trigger.controller_scope != TriggerControllerScope::Any
        || trigger.zone_change_reason != ZoneChangeReasonFilter::Any
        || trigger.step.is_some()
        || trigger.source_tap_condition != crate::SourceTapCondition::Any
        || trigger.activation_cost_filter != crate::TriggerActivationCostFilter::Any
        || trigger.activation_kind_filter != crate::TriggerActivationKindFilter::Any
        || trigger.exclude_source
        || trigger.intervening_condition
            != Some(crate::TriggerConditionDefinition::SourceHasNoCounter {
                counter: crate::CounterKind::PlusOnePlusOne,
            })
        || trigger.observation_condition.is_some()
        || trigger.object_filter != Some(crate::TargetPredicate::PermanentTypes(vec![creature]))
        || trigger.captures != [crate::TriggerCapture::ZoneChangeSuccessor]
        || trigger.condition_program.is_some()
        || ability
            .programs
            .resolution
            .and_then(|id| catalog.program(id))
            != Some(&crate::return_with_counter::program(
                crate::CounterKind::PlusOnePlusOne,
                1,
            ))
    {
        return Err(invalid());
    }
    let text = if reminder == ReminderPolicy::Standard {
        "Undying (When this creature dies, if it had no +1/+1 counters on it, return it to the battlefield under its owner's control with a +1/+1 counter on it.)"
    } else {
        "Undying"
    };
    Ok(vec![RulesTextToken::Text(text.to_owned())])
}

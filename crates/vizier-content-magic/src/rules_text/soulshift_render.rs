//! Decode Soulshift from its typed trigger, target filter and optional move.
use super::super::{RulesTextErrorKind, RulesTextToken};
use crate::{
    AbilityDefinition, AbilityKind, AbilitySource, AbilityZone, DefinitionCatalog, TargetPredicate,
    TriggerControllerScope, TriggerEventKind, TriggerSubject, ZoneChangeReasonFilter,
};

pub(super) fn render(
    catalog: &DefinitionCatalog,
    _face: AbilitySource<'_>,
    ability: &AbilityDefinition,
) -> Result<Vec<RulesTextToken>, RulesTextErrorKind> {
    let invalid = || RulesTextErrorKind::InvalidProgramShape("soulshift typed contract");
    let trigger = ability.trigger.as_ref().ok_or_else(invalid)?;
    if ability.kind != AbilityKind::Triggered
        || ability.activation.is_some()
        || ability.active_zones.zones != [AbilityZone::Battlefield]
        || trigger.event != TriggerEventKind::ZoneChange
        || trigger.from_zone != Some(AbilityZone::Battlefield)
        || trigger.to_zone != Some(AbilityZone::Graveyard)
        || trigger.subject != TriggerSubject::Source
        || trigger.controller_scope != TriggerControllerScope::Any
        || trigger.zone_change_reason != ZoneChangeReasonFilter::Any
        || !trigger.additional_events.is_empty()
        || trigger.object_filter.is_some()
        || trigger.intervening_condition.is_some()
        || trigger.observation_condition.is_some()
        || trigger.exclude_source
        || trigger.step.is_some()
        || trigger.source_tap_condition != crate::SourceTapCondition::Any
        || trigger.activation_cost_filter != crate::TriggerActivationCostFilter::Any
        || trigger.activation_kind_filter != crate::TriggerActivationKindFilter::Any
        || !trigger.captures.is_empty()
        || trigger.condition_program.is_some()
        || ability.resolution_payment.is_some()
        || ability.resolution_object_choice.is_some()
    {
        return Err(invalid());
    }
    let [target] = ability.targets.as_slice() else {
        return Err(invalid());
    };
    let TargetPredicate::SourceControllerZoneCardsWithSubtypesAndManaValue {
        zone: AbilityZone::Graveyard,
        card_types,
        required_subtypes,
        maximum_mana_value,
    } = &target.predicate
    else {
        return Err(invalid());
    };
    if !card_types.is_empty()
        || target.minimum != 1
        || target.maximum != 1
        || target.chooser != crate::TargetChooser::AbilityController
        || catalog
            .registries
            .subtypes
            .id_for("Spirit")
            .is_none_or(|spirit| required_subtypes.as_slice() != [spirit])
    {
        return Err(invalid());
    }
    super::super::optional_target_move_decode::validate(catalog, ability)?;
    Ok(vec![RulesTextToken::Text(format!(
        "Soulshift {maximum_mana_value} (When this creature dies, you may return target Spirit card with mana value {maximum_mana_value} or less from your graveyard to your hand.)"
    ))])
}

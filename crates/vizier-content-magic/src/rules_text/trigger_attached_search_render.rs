//! Render optional basic-land searches from enchanted-creature combat damage.
use vizier_rules::ProgramKind;

use crate::{
    AbilityDefinition, AbilityTrait, DefinitionCatalog, TargetPredicate,
    TriggerActivationCostFilter, TriggerActivationKindFilter, TriggerControllerScope,
    TriggerEventKind, TriggerSubject, ZoneChangeReasonFilter,
};

use super::{RulesTextErrorKind, RulesTextToken, resolution_program, trigger};

pub(super) fn render(
    catalog: &DefinitionCatalog,
    ability: &AbilityDefinition,
) -> Result<Vec<RulesTextToken>, RulesTextErrorKind> {
    let invalid = || RulesTextErrorKind::InvalidProgramShape("attached combat basic-land search");
    let trigger = trigger(ability)?;
    let program = resolution_program(catalog, ability)?;
    if ability.kind != crate::AbilityKind::Triggered
        || ability.activation.is_some()
        || !ability.targets.is_empty()
        || !ability.traits.contains(&AbilityTrait::UsesAttachedObject)
        || trigger.event != TriggerEventKind::Damage
        || !trigger.additional_events.is_empty()
        || trigger.step.is_some()
        || trigger.source_tap_condition != crate::SourceTapCondition::Any
        || trigger.activation_cost_filter != TriggerActivationCostFilter::Any
        || trigger.activation_kind_filter != TriggerActivationKindFilter::Any
        || trigger.condition_program.is_some()
        || trigger.intervening_condition.is_some()
        || trigger.from_zone.is_some()
        || trigger.to_zone.is_some()
        || trigger.zone_change_reason != ZoneChangeReasonFilter::Any
        || trigger.object_filter != Some(TargetPredicate::Player)
        || trigger.controller_scope != TriggerControllerScope::Any
        || trigger.exclude_source
        || trigger.subject != TriggerSubject::AttachedCombatDamageRecipient
        || !trigger.captures.is_empty()
        || trigger.observation_condition.is_some()
        || ability.resolution_payment.is_some()
        || ability.resolution_sacrifice.is_some()
        || program.kind != ProgramKind::TriggerResolution
        || ability.resolution_object_choice.is_some()
        || ability.resolution_number_choice.is_some()
        || ability.mode_choice.is_some()
        || !ability.additional_costs.is_empty()
        || ability.captures != program.captures
        || crate::optional_basic_land_search::tapped(program) != Some(true)
    {
        return Err(invalid());
    }
    Ok(vec![RulesTextToken::Text(
        "Whenever enchanted creature deals combat damage to a player, you may search your library for a basic land card, put that card onto the battlefield tapped, then shuffle.".to_owned(),
    )])
}

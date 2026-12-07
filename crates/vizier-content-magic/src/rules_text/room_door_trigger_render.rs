//! Render per-door observations from their validated trigger and resolution contracts.
use super::{
    fragments::TokenBuilder,
    token::{RulesTextErrorKind, RulesTextToken},
};
use crate::{
    AbilityDefinition, AbilityKind, AbilitySource, AbilityZone, DefinitionCatalog,
    SourceTapCondition, TargetPredicate, TriggerActivationCostFilter, TriggerActivationKindFilter,
    TriggerControllerScope, TriggerEventKind, TriggerSubject, ZoneChangeReasonFilter,
};

pub(super) fn render(
    catalog: &DefinitionCatalog,
    face: AbilitySource<'_>,
    ability: &AbilityDefinition,
) -> Result<Vec<RulesTextToken>, RulesTextErrorKind> {
    let invalid = || RulesTextErrorKind::InvalidProgramShape("Room door trigger");
    let trigger = ability.trigger.as_ref().ok_or_else(invalid)?;
    if ability.kind != AbilityKind::Triggered
        || trigger.event != TriggerEventKind::RoomDoorUnlocked
        || trigger.subject != TriggerSubject::Source
        || trigger.controller_scope != TriggerControllerScope::SourceController
        || trigger.to_zone.is_some()
        || trigger.from_zone.is_some()
        || trigger.step.is_some()
        || trigger.source_tap_condition != SourceTapCondition::Any
        || trigger.activation_cost_filter != TriggerActivationCostFilter::Any
        || trigger.activation_kind_filter != TriggerActivationKindFilter::Any
        || trigger.zone_change_reason != ZoneChangeReasonFilter::Any
        || !trigger.additional_events.is_empty()
        || !trigger.captures.is_empty()
        || trigger.condition_program.is_some()
        || trigger.intervening_condition.is_some()
        || trigger.observation_condition.is_some()
        || trigger.object_filter.is_some()
        || trigger.exclude_source
        || ability.active_zones.zones != [AbilityZone::Battlefield]
        || ability.activation.is_some()
        || !ability.additional_costs.is_empty()
        || ability.mode_choice.is_some()
        || ability.link.is_some()
        || ability.resolution_object_choice.is_some()
        || ability.resolution_number_choice.is_some()
        || ability.resolution_subgame.is_some()
        || !ability.resolution_objects.is_empty()
        || !ability.resolution_mana_spend_restrictions.is_empty()
        || !ability.static_contributions.is_empty()
        || ability.resolution_payment.is_some()
        || ability.resolution_sacrifice.is_some()
    {
        return Err(invalid());
    }
    let mut output = TokenBuilder::default();
    output.text("When you unlock this door, ");
    if ability.targets.is_empty() {
        let mut instruction = ability.clone();
        instruction.trigger = None;
        let mut tokens = super::misc_render::render_token_creation(catalog, face, &instruction)?;
        if let Some(RulesTextToken::Text(text)) = tokens.first_mut() {
            text.get_mut(..1)
                .ok_or_else(invalid)?
                .make_ascii_lowercase();
        }
        output.extend(tokens);
    } else if let Ok(mut tokens) = super::numeric_render::render_damage(catalog, face, ability) {
        if let Some(RulesTextToken::Text(text)) = tokens.first_mut() {
            text.get_mut(..1)
                .ok_or_else(invalid)?
                .make_ascii_lowercase();
        }
        output.extend(tokens);
    } else {
        let [target] = ability.targets.as_slice() else {
            return Err(invalid());
        };
        let creature = catalog
            .registries
            .card_types
            .id_for("Creature")
            .ok_or_else(invalid)?;
        if target.minimum != 0
            || target.maximum != 2
            || !target.distinct
            || target.chooser != crate::TargetChooser::AbilityController
            || target.predicate != TargetPredicate::PermanentTypes(vec![creature])
            || super::ordered_object_effects_render::decode_support_counters(
                super::misc_render::resolution_program(catalog, ability)?,
                target,
            )?
            .is_some()
        {
            return Err(invalid());
        }
        output.text("put a +1/+1 counter on each of up to two target creatures.");
    }
    Ok(output.finish())
}

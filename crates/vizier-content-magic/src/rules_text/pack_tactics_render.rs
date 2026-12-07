//! Render the historical attack guard around its independently decoded effect.
use super::fragments::{TokenBuilder, source_subject};
use super::token::{RulesTextErrorKind, RulesTextToken};
use crate::{AbilityDefinition, AbilitySource, DefinitionCatalog, TriggerObservationCondition};
use vizier_rules::ActionKind;

pub(super) fn render(
    catalog: &DefinitionCatalog,
    face: AbilitySource<'_>,
    ability: &AbilityDefinition,
) -> Result<Vec<RulesTextToken>, RulesTextErrorKind> {
    let invalid = || RulesTextErrorKind::InvalidProgramShape("historical attack power guard");
    let trigger = ability.trigger.as_ref().ok_or_else(invalid)?;
    let chosen_entry = super::chosen_attacking_render::effect(catalog, ability);
    let Some(TriggerObservationCondition::DeclaredAttackersTotalPowerAtLeast(threshold)) =
        trigger.observation_condition
    else {
        return Err(invalid());
    };
    if ability.kind != crate::AbilityKind::Triggered
        || trigger.event != crate::TriggerEventKind::AttackersDeclared
        || trigger.subject != crate::TriggerSubject::Source
        || trigger.controller_scope != crate::TriggerControllerScope::Any
        || trigger.step.is_some()
        || trigger.from_zone.is_some()
        || trigger.to_zone.is_some()
        || trigger.object_filter.is_some()
        || trigger.exclude_source
        || trigger.source_tap_condition != crate::SourceTapCondition::Any
        || trigger.activation_cost_filter != crate::TriggerActivationCostFilter::Any
        || trigger.activation_kind_filter != crate::TriggerActivationKindFilter::Any
        || trigger.zone_change_reason != crate::ZoneChangeReasonFilter::Any
        || !trigger.additional_events.is_empty()
        || if chosen_entry.is_some() {
            trigger.captures != [crate::TriggerCapture::DefendingPlayer]
        } else {
            !trigger.captures.is_empty()
        }
        || trigger.condition_program.is_some()
        || trigger.intervening_condition.is_some()
        || ability.activation.is_some()
        || ability.resolution_payment.is_some()
        || ability.resolution_sacrifice.is_some()
        || (ability.resolution_object_choice.is_some() && chosen_entry.is_none())
    {
        return Err(invalid());
    }
    let mut ordinary = ability.clone();
    ordinary
        .trigger
        .as_mut()
        .ok_or_else(invalid)?
        .observation_condition = None;
    // The existing keyword decoder validates both its contribution and duration.
    if let Ok(mut tokens) = super::continuous_render::render_grant_keyword(catalog, face, &ordinary)
    {
        let text = tokens
            .iter_mut()
            .find_map(|token| match token {
                RulesTextToken::Text(text) if text.contains(" attacks, ") => Some(text),
                _ => None,
            })
            .ok_or_else(invalid)?;
        *text = text.replace(" attacks, ", &format!(" attacks, if you attacked with creatures with total power {threshold} or greater this combat, "));
        if labelled(catalog, ability) {
            tokens.insert(0, RulesTextToken::Text("Pack tactics — ".into()));
        }
        return Ok(tokens);
    }
    let mut out = TokenBuilder::default();
    if labelled(catalog, ability) {
        out.text("Pack tactics — ");
    }
    out.text("Whenever ");
    out.extend(source_subject(catalog, face, ability, false));
    out.text(format!(" attacks, if you attacked with creatures with total power {threshold} or greater this combat, "));
    let program = super::misc_render::resolution_program(catalog, ability)?;
    let decoder = super::decode::ProgramDecoder::new(program)?;
    if let Some(tokens) = chosen_entry {
        out.extend(tokens);
    } else if decoder.action(ActionKind::VentureIntoDungeon).is_ok() {
        decoder.require_action(ActionKind::VentureIntoDungeon)?;
        out.text("venture into the dungeon.");
    } else {
        out.extend(super::source_trigger_effect_render::render(
            catalog, ability,
        )?);
    }
    Ok(out.finish())
}

fn labelled(catalog: &DefinitionCatalog, ability: &AbilityDefinition) -> bool {
    super::artifact_animation_render::mechanic_name(catalog, ability)
        == Some("trigger.pack_tactics")
}

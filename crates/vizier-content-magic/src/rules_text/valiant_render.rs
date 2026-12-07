//! Source-blind decoding of the friendly-target ordinal and ordinary instructions.
use super::{
    fragments::TokenBuilder,
    token::{RulesTextErrorKind, RulesTextToken, TermCase},
};
use crate::{
    AbilityDefinition, AbilityKind, AbilitySource, DefinitionCatalog, SourceTapCondition,
    TriggerControllerScope, TriggerEventKind, TriggerObservationCondition, TriggerSubject,
};

pub(super) fn render(
    catalog: &DefinitionCatalog,
    face: AbilitySource<'_>,
    ability: &AbilityDefinition,
) -> Result<Vec<RulesTextToken>, RulesTextErrorKind> {
    let invalid = || RulesTextErrorKind::InvalidProgramShape("source first friendly target");
    let trigger = ability.trigger.as_ref().ok_or_else(invalid)?;
    if ability.kind != AbilityKind::Triggered
        || trigger.event != TriggerEventKind::BecomesTarget
        || trigger.subject != TriggerSubject::Source
        || trigger.controller_scope != TriggerControllerScope::SourceController
        || trigger.observation_condition
            != Some(TriggerObservationCondition::FriendlyTargetOrdinal(1))
        || trigger.source_tap_condition != SourceTapCondition::Any
        || trigger.step.is_some()
        || trigger.from_zone.is_some()
        || trigger.to_zone.is_some()
        || trigger.object_filter.is_some()
        || trigger.exclude_source
        || !trigger.additional_events.is_empty()
        || !trigger.captures.is_empty()
        || trigger.condition_program.is_some()
        || trigger.intervening_condition.is_some()
        || trigger.activation_cost_filter != crate::TriggerActivationCostFilter::Any
        || trigger.activation_kind_filter != crate::TriggerActivationKindFilter::Any
        || trigger.zone_change_reason != crate::ZoneChangeReasonFilter::Any
        || ability.activation.is_some()
        || ability.resolution_payment.is_some()
        || ability.resolution_sacrifice.is_some()
    {
        return Err(invalid());
    }
    let program = super::misc_render::resolution_program(catalog, ability)?;
    let mut effect = if let Some(count) = crate::optional_discard_followup::decode(program) {
        vec![RulesTextToken::Text(if count == 1 {
            "you may discard a card. If you do, draw a card.".to_owned()
        } else {
            format!("you may discard a card. If you do, draw {count} cards.")
        })]
    } else {
        super::action_render::render_set_tapped(catalog, face, ability)
            .or_else(|_| super::action_render::render_object_set_pump(catalog, face, ability))
            .or_else(|_| super::source_trigger_effect_render::render(catalog, ability))?
    };
    match effect.first_mut().ok_or_else(invalid)? {
        RulesTextToken::Text(text) => {
            if !program
                .operations
                .iter()
                .any(|op| matches!(op, vizier_rules::Operation::ConstSubtype { .. }))
            {
                text.get_mut(..1)
                    .ok_or_else(invalid)?
                    .make_ascii_lowercase();
            }
        }
        RulesTextToken::PlayerReference(_, case) => *case = TermCase::Lowercase,
        _ => return Err(invalid()),
    }
    let valiant = super::artifact_animation_render::mechanic_name(catalog, ability)
        == Some("trigger.valiant");
    for token in &mut effect {
        if let RulesTextToken::Text(text) = token {
            *text = text.replace(" on this creature.", " on it.");
            *text = text.replace("this creature gets ", "it gets ");
        }
    }
    let mut output = TokenBuilder::default();
    if valiant {
        output.text("Valiant — ");
    }
    output.text("Whenever this creature becomes the target of a spell or ability you control for the first time each turn, ");
    output.extend(effect);
    Ok(output.finish())
}

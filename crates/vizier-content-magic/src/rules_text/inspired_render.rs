//! Render source untap triggers using their existing typed effect programs.
use super::fragments::{TokenBuilder, object_subject};
use super::token::{RulesTextErrorKind, RulesTextToken};
use crate::{
    AbilityDefinition, AbilitySource, DefinitionCatalog, TriggerControllerScope, TriggerEventKind,
    TriggerSubject,
};

pub(super) fn render(
    catalog: &DefinitionCatalog,
    face: AbilitySource<'_>,
    ability: &AbilityDefinition,
) -> Result<Vec<RulesTextToken>, RulesTextErrorKind> {
    let invalid = || RulesTextErrorKind::InvalidProgramShape("source untap trigger");
    let trigger = ability.trigger.as_ref().ok_or_else(invalid)?;
    if trigger.event != TriggerEventKind::BecomesUntapped
        || trigger.subject != TriggerSubject::Source
        || trigger.controller_scope != TriggerControllerScope::SourceController
        || trigger.object_filter.is_some()
        || trigger.step.is_some()
        || trigger.from_zone.is_some()
        || trigger.to_zone.is_some()
        || !trigger.additional_events.is_empty()
        || trigger.condition_program.is_some()
        || trigger.intervening_condition.is_some()
        || !matches!(
            trigger.observation_condition,
            None | Some(crate::TriggerObservationCondition::OnlyOnceEachTurn)
        )
    {
        return Err(invalid());
    }
    let mut effect = super::source_trigger_effect_render::render(catalog, ability)?;
    // In this clause the pronoun refers to the same source, not a target.
    for token in &mut effect {
        if let RulesTextToken::Text(text) = token {
            *text = text.replace("this creature", "it");
        }
    }
    let mut output = TokenBuilder::default();
    if catalog
        .registries
        .mechanics
        .get(ability.mechanic)
        .is_some_and(|entry| entry.external_id == "trigger.inspired")
    {
        output.text("Inspired — ");
    }
    output.text("Whenever ");
    output.extend(object_subject(catalog, face, false));
    output.text(" becomes untapped, ");
    output.extend(effect);
    if trigger.observation_condition == Some(crate::TriggerObservationCondition::OnlyOnceEachTurn) {
        output.text(" This ability triggers only once each turn.");
    }
    Ok(output.finish())
}

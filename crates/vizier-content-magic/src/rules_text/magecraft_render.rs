//! Render cast-or-copy triggers from their typed filter and effect programs.
use super::fragments::TokenBuilder;
use super::token::{RulesTextErrorKind, RulesTextToken};
use crate::{
    AbilityDefinition, AbilitySource, DefinitionCatalog, SourceTapCondition, TargetPredicate,
    TriggerControllerScope, TriggerDefinition, TriggerEventKind, TriggerSubject,
};

pub(super) fn render(
    catalog: &DefinitionCatalog,
    _face: AbilitySource<'_>,
    ability: &AbilityDefinition,
) -> Result<Vec<RulesTextToken>, RulesTextErrorKind> {
    let error = RulesTextErrorKind::InvalidProgramShape("cast-or-copy instant or sorcery trigger");
    let trigger = ordinary_cast_trigger(ability, &error)?;
    let Some(TargetPredicate::SpellTypes(types)) = &trigger.object_filter else {
        return Err(error);
    };
    let mut names = types
        .iter()
        .map(|id| {
            catalog
                .registries
                .card_types
                .get(*id)
                .map(|entry| entry.external_id.as_str())
        })
        .collect::<Vec<_>>();
    names.sort();
    if names != [Some("Instant"), Some("Sorcery")]
        || (!trigger.additional_events.is_empty()
            && trigger.additional_events != [TriggerEventKind::SpellCopied])
        || trigger.controller_scope != TriggerControllerScope::SourceController
    {
        return Err(error);
    }
    let mut output = TokenBuilder::default();
    if catalog
        .registries
        .mechanics
        .get(ability.mechanic)
        .is_some_and(|entry| entry.external_id == "trigger.magecraft")
    {
        output.text("Magecraft — ");
    }
    output.text(if trigger.additional_events.is_empty() {
        "Whenever you cast an instant or sorcery spell, "
    } else {
        "Whenever you cast or copy an instant or sorcery spell, "
    });
    output.extend(super::source_trigger_effect_render::render(
        catalog, ability,
    )?);
    Ok(output.finish())
}

pub(super) fn render_fixed_cast_pump(
    catalog: &DefinitionCatalog,
    _face: AbilitySource<'_>,
    ability: &AbilityDefinition,
) -> Result<Vec<RulesTextToken>, RulesTextErrorKind> {
    let error = RulesTextErrorKind::InvalidProgramShape("fixed spell-cast pump");
    let trigger = ordinary_cast_trigger(ability, &error)?;
    if !trigger.additional_events.is_empty() {
        return Err(error);
    }
    let mut output = TokenBuilder::default();
    super::trigger_render::append_spell_cast_prefix(&mut output, catalog, trigger)?;
    output.text(", ");
    output.extend(super::source_trigger_effect_render::render(
        catalog, ability,
    )?);
    Ok(output.finish())
}

pub(super) fn ordinary_cast_trigger<'a>(
    ability: &'a AbilityDefinition,
    error: &RulesTextErrorKind,
) -> Result<&'a TriggerDefinition, RulesTextErrorKind> {
    let trigger = ability.trigger.as_deref().ok_or_else(|| error.clone())?;
    if trigger.event != TriggerEventKind::SpellCast
        || trigger.subject != TriggerSubject::Any
        || trigger.source_tap_condition != SourceTapCondition::Any
        || trigger.from_zone.is_some()
        || trigger.to_zone.is_some()
        || trigger.step.is_some()
        || trigger.exclude_source
        || !trigger.captures.is_empty()
        || trigger.observation_condition.is_some()
        || trigger.intervening_condition.is_some()
        || trigger.condition_program.is_some()
        || ability.resolution_payment.is_some()
        || ability.resolution_sacrifice.is_some()
        || !ability.targets.is_empty()
    {
        return Err(error.clone());
    }
    Ok(trigger)
}

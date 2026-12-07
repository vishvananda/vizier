//! Rules text for an upkeep trigger that copies an Aura's attached creature.

use crate::{
    AbilityDefinition, AbilitySource, AbilityTrait, DefinitionCatalog, TriggerControllerScope,
    TriggerEventKind, TriggerStep, TriggerSubject,
};

use super::super::fragments::{TokenBuilder, effect_recipient};
use super::super::token::{RulesTextErrorKind, RulesTextToken};
use super::{resolution_program, trigger};

pub(super) fn render(
    catalog: &DefinitionCatalog,
    face: AbilitySource<'_>,
    ability: &AbilityDefinition,
) -> Result<Vec<RulesTextToken>, RulesTextErrorKind> {
    let trigger = trigger(ability)?;
    if trigger.event != TriggerEventKind::StepOrPhase
        || trigger.step != Some(TriggerStep::Upkeep)
        || trigger.controller_scope != TriggerControllerScope::SourceController
        || trigger.subject != TriggerSubject::AttachedObject
        || !trigger.additional_events.is_empty()
        || trigger.from_zone.is_some()
        || trigger.to_zone.is_some()
        || trigger.object_filter.is_some()
        || trigger.exclude_source
        || !ability.traits.contains(&AbilityTrait::UsesAttachedObject)
        || !ability.targets.is_empty()
        || ability.resolution_payment.is_some()
        || ability.resolution_sacrifice.is_some()
        || ability.resolution_object_choice.is_some()
    {
        return Err(RulesTextErrorKind::InvalidProgramShape(
            "attached-creature upkeep copy trigger",
        ));
    }
    let program = resolution_program(catalog, ability)?;
    if *program != crate::attached_token_copy_program::program() {
        return Err(RulesTextErrorKind::InvalidProgramShape(
            "attached-creature copy trigger resolution",
        ));
    }

    let mut output = TokenBuilder::default();
    output.text("At the beginning of your upkeep, create a token that's a copy of ");
    output.extend(effect_recipient(catalog, face, ability, false)?);
    output.text(".");
    Ok(output.finish())
}

use crate::{
    AbilityDefinition, AbilitySource, AbilityTrait, DefinitionCatalog, TriggerControllerScope,
    TriggerEventKind, TriggerStep, TriggerSubject,
};

use super::fragments::TokenBuilder;
use super::token::{RulesTextErrorKind, RulesTextToken};

pub(super) fn render(
    catalog: &DefinitionCatalog,
    _face: AbilitySource<'_>,
    ability: &AbilityDefinition,
) -> Result<Vec<RulesTextToken>, RulesTextErrorKind> {
    let trigger = ability
        .trigger
        .as_ref()
        .ok_or(RulesTextErrorKind::InvalidProgramShape(
            "attached creature upkeep trigger",
        ))?;
    if trigger.event != TriggerEventKind::StepOrPhase
        || trigger.step != Some(TriggerStep::Upkeep)
        || trigger.controller_scope != TriggerControllerScope::AttachedController
        || trigger.subject != TriggerSubject::AttachedObject
        || !ability.traits.contains(&AbilityTrait::UsesAttachedObject)
    {
        return Err(RulesTextErrorKind::InvalidProgramShape(
            "attached creature controller upkeep trigger",
        ));
    }
    let program = ability
        .programs
        .resolution
        .and_then(|id| catalog.program(id))
        .ok_or(RulesTextErrorKind::InvalidProgramShape(
            "attached creature upkeep resolution",
        ))?;
    if !has_optional_random_discard_untap_shape(program) {
        return Err(RulesTextErrorKind::InvalidProgramShape(
            "optional random discard followed by attached creature untap",
        ));
    }

    let mut output = TokenBuilder::default();
    output.text("At the beginning of the upkeep of enchanted creature's controller, that player may discard a card at random. If the player does, untap that creature.");
    Ok(output.finish())
}

fn has_optional_random_discard_untap_shape(program: &vizier_rules::Program) -> bool {
    crate::attached_upkeep_discard::matches(program)
}

//! Source-independent Vivid rendering from verified programs.
use super::super::{
    fragments::{TokenBuilder, ability_activation_prefix},
    token::{RulesTextErrorKind, RulesTextToken},
};
use crate::{AbilityDefinition, AbilityKind, AbilitySource, DefinitionCatalog};

pub(super) fn render(
    catalog: &DefinitionCatalog,
    face: AbilitySource<'_>,
    ability: &AbilityDefinition,
) -> Result<Vec<RulesTextToken>, RulesTextErrorKind> {
    let invalid = || RulesTextErrorKind::InvalidProgramShape("controlled permanent colors");
    let mut output = TokenBuilder::default();
    output.text("Vivid — ");
    let program = ability
        .programs
        .resolution
        .and_then(|id| catalog.program(id))
        .ok_or_else(invalid)?;
    if ability.kind == AbilityKind::Activated
        && program == &crate::vivid::mana()
        && ability
            .activation
            .as_ref()
            .is_some_and(|a| a.is_mana_ability)
    {
        output.extend(ability_activation_prefix(catalog, face, ability)?);
        output.text("For each color among permanents you control, add one mana of that color.");
    } else if ability.kind == AbilityKind::Triggered && program == &crate::vivid::draw() {
        let trigger = ability.trigger.as_ref().ok_or_else(invalid)?;
        if super::super::trigger_render::append_simple_trigger_prefix(
            &mut output,
            catalog,
            face,
            ability,
            trigger,
        )? != super::super::trigger_render::SimpleTriggerContext::SourceEnters
        {
            return Err(invalid());
        }
        output.text(", draw cards equal to the number of colors among permanents you control.");
    } else {
        return Err(invalid());
    }
    Ok(output.finish())
}

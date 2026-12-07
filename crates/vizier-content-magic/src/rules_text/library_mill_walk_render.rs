use crate::{AbilityDefinition, AbilitySource, DefinitionCatalog};

use super::fragments::{TokenBuilder, ability_activation_prefix, source_subject};
use super::misc_render::resolution_program;
use super::token::{RulesTextErrorKind, RulesTextToken};

pub(super) fn render(
    catalog: &DefinitionCatalog,
    face: AbilitySource<'_>,
    ability: &AbilityDefinition,
) -> Result<Vec<RulesTextToken>, RulesTextErrorKind> {
    if !crate::library_mill_walk::matches_program(resolution_program(catalog, ability)?) {
        return Err(RulesTextErrorKind::InvalidProgramShape("library mill walk"));
    }
    let mut output = TokenBuilder::default();
    output.extend(ability_activation_prefix(catalog, face, ability)?);
    output.text("Target opponent mills a card, then repeats this process until a creature card or X cards have been put into their graveyard this way, whichever comes first. If one or more creature cards were put into that graveyard this way, sacrifice ");
    output.extend(source_subject(catalog, face, ability, false));
    output.text(" and put one of them onto the battlefield under your control. X can't be 0.");
    Ok(output.finish())
}

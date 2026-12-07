use crate::{AbilityDefinition, AbilityKind, AbilitySource, DefinitionCatalog};

use super::decode::ProgramDecoder;
use super::fragments::TokenBuilder;
use super::token::{RulesTextErrorKind, RulesTextToken};
use super::vocabulary::color_name;

pub(super) fn render_color_creatures(
    catalog: &DefinitionCatalog,
    _face: AbilitySource<'_>,
    ability: &AbilityDefinition,
) -> Result<Vec<RulesTextToken>, RulesTextErrorKind> {
    if ability.kind != AbilityKind::Spell
        || ability.activation.is_some()
        || !ability.targets.is_empty()
    {
        return Err(RulesTextErrorKind::InvalidProgramShape(
            "tap color-creature ability shape",
        ));
    }
    let color =
        ProgramDecoder::new(resolution_program(catalog, ability)?)?.tap_color_creatures()?;
    let mut output = TokenBuilder::default();
    output.text("Tap all ");
    output.text(color_name(color));
    output.text(" creatures.");
    Ok(output.finish())
}

fn resolution_program<'a>(
    catalog: &'a DefinitionCatalog,
    ability: &AbilityDefinition,
) -> Result<&'a vizier_rules::Program, RulesTextErrorKind> {
    ability
        .programs
        .resolution
        .and_then(|id| catalog.program(id))
        .ok_or(RulesTextErrorKind::InvalidProgramShape(
            "resolution program",
        ))
}

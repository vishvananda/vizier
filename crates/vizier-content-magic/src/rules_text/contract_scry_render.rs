use crate::{AbilityDefinition, AbilityKind, AbilitySource, DefinitionCatalog};

use super::super::decode::ProgramDecoder;
use super::super::fragments::TokenBuilder;
use super::super::token::RulesTextErrorKind;

pub(super) fn append(
    output: &mut TokenBuilder,
    decoder: &ProgramDecoder<'_>,
    catalog: &DefinitionCatalog,
    face: AbilitySource<'_>,
    ability: &AbilityDefinition,
    mechanic: &str,
) -> Result<(), RulesTextErrorKind> {
    let draw_first = mechanic == "zone.draw_then_scry";
    let count = decoder.scry_count(draw_first)?;
    if ability.kind == AbilityKind::Activated {
        super::append_activation(output, catalog, face, ability)?;
        if draw_first {
            output.text(format!("Draw a card, then scry {count}."));
            return Ok(());
        }
    }
    if draw_first {
        output.text("Draw a card. ");
    }
    output.text(format!("Scry {count}."));
    Ok(())
}

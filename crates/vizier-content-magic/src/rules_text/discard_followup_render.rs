//! Source-blind rendering of mandatory discard with a conditional draw.
use super::fragments::{TokenBuilder, ability_activation_prefix};
use super::token::{NumberStyle, NumberToken, RulesTextErrorKind, RulesTextToken};
use crate::{AbilityDefinition, AbilityKind, AbilitySource, DefinitionCatalog};
pub(super) fn render(
    catalog: &DefinitionCatalog,
    face: AbilitySource<'_>,
    ability: &AbilityDefinition,
) -> Result<Vec<RulesTextToken>, RulesTextErrorKind> {
    let invalid = RulesTextErrorKind::InvalidProgramShape("discard then conditional draw");
    if ability.kind != AbilityKind::Activated {
        return Err(invalid);
    }
    let count = ability
        .programs
        .resolution
        .and_then(|id| catalog.program(id))
        .and_then(crate::decode_discard_followup)
        .ok_or(invalid)?;
    let mut output = TokenBuilder::default();
    output.extend(ability_activation_prefix(catalog, face, ability)?);
    output.text("Discard a card. If you do, draw ");
    if count == 1 {
        output.text("a card");
    } else {
        output.token(RulesTextToken::Number(NumberToken {
            expression: crate::NumberExpr::Constant(i64::from(count)),
            style: NumberStyle::Word,
        }));
        output.text(" cards");
    }
    output.text(".");
    Ok(output.finish())
}

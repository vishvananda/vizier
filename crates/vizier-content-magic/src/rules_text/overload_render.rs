//! Render the printed instruction and overload cost from typed casting forms.
use super::{RulesTextBlock, RulesTextErrorKind, RulesTextRenderer, RulesTextToken};
use crate::AbilityDefinition;

pub(super) fn block(
    renderer: &RulesTextRenderer<'_>,
    catalog: &crate::DefinitionCatalog,
    ability: &AbilityDefinition,
) -> Result<RulesTextBlock, RulesTextErrorKind> {
    let choice = ability
        .mode_choice
        .as_ref()
        .ok_or(RulesTextErrorKind::InvalidProgramShape("overload forms"))?;
    let cost = choice
        .overload
        .and_then(|cost| catalog.cost(cost))
        .ok_or(RulesTextErrorKind::InvalidProgramShape("overload cost"))?;
    let mut printed = ability.clone();
    printed.mode_choice = None;
    let mut block = renderer.render_ability(&printed)?;
    block
        .tokens
        .push(RulesTextToken::Text("\nOverload ".to_owned()));
    block
        .tokens
        .extend(cost.symbols.iter().cloned().map(RulesTextToken::ManaSymbol));
    Ok(block)
}

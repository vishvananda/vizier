//! Render only the typed modal cost; Oracle source text is not consulted.
use super::{RulesTextErrorKind, RulesTextToken};
use crate::{DefinitionCatalog, ModeChoiceDefinition};

pub(super) fn render(
    catalog: &DefinitionCatalog,
    choice: &ModeChoiceDefinition,
) -> Result<Vec<RulesTextToken>, RulesTextErrorKind> {
    let Some(cost) = &choice.entwine else {
        return Ok(Vec::new());
    };
    let mut tokens = vec![RulesTextToken::Text(
        if cost.additional_costs.is_empty() {
            "\nEntwine "
        } else {
            "\nEntwine—"
        }
        .to_owned(),
    )];
    if cost.additional_costs.is_empty() {
        tokens.extend(super::fragments::mana_cost_tokens(catalog, cost.mana_cost)?);
    } else {
        let mana = catalog
            .cost(cost.mana_cost)
            .ok_or(RulesTextErrorKind::InvalidProgramShape("entwine cost"))?;
        if !mana.symbols.is_empty() {
            tokens.extend(super::fragments::mana_cost_tokens(catalog, cost.mana_cost)?);
            tokens.push(RulesTextToken::Text(", ".to_owned()));
        }
        tokens.extend(super::fragments::additional_cost_tokens(
            catalog,
            &cost.additional_costs,
        )?);
        tokens.push(RulesTextToken::Text(".".to_owned()));
    }
    Ok(tokens)
}

//! Render the cost from typed data, before the ordinary modal instructions.
use super::{RulesTextErrorKind, RulesTextToken};
use crate::{DefinitionCatalog, ModeChoiceDefinition};

pub(super) fn render(
    catalog: &DefinitionCatalog,
    choice: &ModeChoiceDefinition,
) -> Result<Vec<RulesTextToken>, RulesTextErrorKind> {
    let Some(cost) = &choice.escalate else {
        return Ok(Vec::new());
    };
    let mut tokens = vec![RulesTextToken::Text(
        if cost.additional_costs.is_empty() {
            "Escalate "
        } else {
            "Escalate—"
        }
        .to_owned(),
    )];
    let mana = catalog
        .cost(cost.mana_cost)
        .ok_or(RulesTextErrorKind::InvalidProgramShape("escalate cost"))?;
    if !mana.symbols.is_empty() {
        tokens.extend(super::fragments::mana_cost_tokens(catalog, cost.mana_cost)?);
        if !cost.additional_costs.is_empty() {
            tokens.push(RulesTextToken::Text(", ".to_owned()));
        }
    }
    if !cost.additional_costs.is_empty() {
        tokens.extend(super::fragments::additional_cost_tokens(
            catalog,
            &cost.additional_costs,
        )?);
        tokens.push(RulesTextToken::Text(".".to_owned()));
    }
    tokens.push(RulesTextToken::Text("\n".to_owned()));
    Ok(tokens)
}

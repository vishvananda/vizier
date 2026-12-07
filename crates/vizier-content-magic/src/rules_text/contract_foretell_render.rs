use vizier_rules::Operation;

use crate::{AbilityDefinition, AbilityKind, DefinitionCatalog};

use super::contract_render::resolution_program;
use super::fragments::{TokenBuilder, mana_cost_tokens};
use super::token::{RulesTextErrorKind, RulesTextToken};

pub(super) fn render(
    catalog: &DefinitionCatalog,
    ability: &AbilityDefinition,
) -> Result<Vec<RulesTextToken>, RulesTextErrorKind> {
    if ability.kind != AbilityKind::Activated
        || !matches!(
            resolution_program(catalog, ability)?.operations.as_slice(),
            [Operation::Return]
        )
    {
        return Err(RulesTextErrorKind::InvalidProgramShape(
            "foretell special action",
        ));
    }
    let cost = ability
        .activation
        .as_ref()
        .and_then(|activation| activation.mana_cost)
        .ok_or(RulesTextErrorKind::InvalidProgramShape("foretell cost"))?;
    let mut output = TokenBuilder::default();
    output.text("Foretell ");
    let tokens = mana_cost_tokens(catalog, cost)?;
    if tokens.is_empty() {
        output.text("{0}");
    } else {
        output.extend(tokens);
    }
    Ok(output.finish())
}

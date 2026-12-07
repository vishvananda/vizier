//! Surge renders from its typed casting contract, never retained Oracle text.
use super::{RulesTextErrorKind, RulesTextToken, fragments::mana_cost_tokens};
use crate::{AbilityDefinition, AbilityKind, AbilityZone, DefinitionCatalog};

pub(super) fn render(
    catalog: &DefinitionCatalog,
    ability: &AbilityDefinition,
    reminder: bool,
) -> Result<Vec<RulesTextToken>, RulesTextErrorKind> {
    let invalid = || RulesTextErrorKind::InvalidProgramShape("surge casting cost");
    if ability.kind != AbilityKind::Activated
        || ability.active_zones.zones != [AbilityZone::Hand]
        || !ability.targets.is_empty()
        || !ability.additional_costs.is_empty()
    {
        return Err(invalid());
    }
    if let Some(id) = ability.programs.resolution {
        let program = catalog.program(id).ok_or_else(invalid)?;
        if program.operations != [vizier_rules::Operation::Return] {
            return Err(invalid());
        }
    }
    let cost = ability
        .activation
        .as_ref()
        .and_then(|activation| activation.mana_cost)
        .ok_or_else(invalid)?;
    let mut tokens = vec![RulesTextToken::Text("Surge ".to_owned())];
    let mana = mana_cost_tokens(catalog, cost)?;
    if mana.is_empty() {
        tokens.push(RulesTextToken::Text("{0}".to_owned()));
    } else {
        tokens.extend(mana);
    }
    if reminder {
        tokens.push(RulesTextToken::Text(" (You may cast this spell for its surge cost if you or a teammate has cast another spell this turn.)".to_owned()));
    }
    Ok(tokens)
}

//! Dash's alternative-cost presentation comes from its linked typed ability.
use super::{
    fragments::mana_cost_tokens,
    token::{RulesTextErrorKind, RulesTextToken},
};
use crate::{AbilityDefinition, AbilityKind, AbilityZone, DefinitionCatalog};

pub(super) fn render(
    catalog: &DefinitionCatalog,
    ability: &AbilityDefinition,
    reminder: bool,
) -> Result<Vec<RulesTextToken>, RulesTextErrorKind> {
    if ability.kind != AbilityKind::Activated
        || ability.active_zones.zones != [AbilityZone::Hand]
        || !ability.targets.is_empty()
        || !ability.additional_costs.is_empty()
        || catalog.linked_ability_pair(ability.id).is_none()
    {
        return Err(RulesTextErrorKind::InvalidProgramShape("dash shape"));
    }
    let cost = ability
        .activation
        .as_ref()
        .and_then(|activation| activation.mana_cost)
        .ok_or(RulesTextErrorKind::InvalidProgramShape("dash cost"))?;
    let mut tokens = vec![RulesTextToken::Text("Dash ".to_owned())];
    let mana = mana_cost_tokens(catalog, cost)?;
    if mana.is_empty() {
        tokens.push(RulesTextToken::Text("{0}".to_owned()));
    } else {
        tokens.extend(mana);
    }
    if reminder {
        tokens.push(RulesTextToken::Text(" (You may cast this spell for its dash cost. If you do, it gains haste, and it's returned from the battlefield to its owner's hand at the beginning of the next end step.)".to_owned()));
    }
    Ok(tokens)
}

//! Render the cost and permission from blitz's typed activated definition.
use super::{
    fragments::{additional_cost_tokens, mana_cost_tokens},
    token::{RulesTextErrorKind, RulesTextToken},
};
use crate::{AbilityDefinition, AbilityKind, AbilityZone, DefinitionCatalog};

pub(super) fn render(
    catalog: &DefinitionCatalog,
    ability: &AbilityDefinition,
    reminder: bool,
) -> Result<Vec<RulesTextToken>, RulesTextErrorKind> {
    if ability.kind != AbilityKind::Activated
        || !ability.targets.is_empty()
        || catalog.linked_ability_pair(ability.id).is_none()
    {
        return Err(RulesTextErrorKind::InvalidProgramShape("blitz shape"));
    }
    let cost = ability
        .activation
        .as_ref()
        .and_then(|a| a.mana_cost)
        .ok_or(RulesTextErrorKind::InvalidProgramShape("blitz cost"))?;
    let mut tokens = vec![RulesTextToken::Text(
        if ability.additional_costs.is_empty() {
            "Blitz "
        } else {
            "Blitz—"
        }
        .into(),
    )];
    let mana = mana_cost_tokens(catalog, cost)?;
    if mana.is_empty() {
        tokens.push(RulesTextToken::Text("{0}".into()));
    } else {
        tokens.extend(mana);
    }
    for additional in &ability.additional_costs {
        tokens.push(RulesTextToken::Text(", ".into()));
        tokens.extend(additional_cost_tokens(
            catalog,
            std::slice::from_ref(additional),
        )?);
    }
    if !ability.additional_costs.is_empty() {
        tokens.push(RulesTextToken::Text(".".into()));
    }
    if reminder {
        tokens.push(RulesTextToken::Text(" (If you cast this spell for its blitz cost, it gains haste and \"When this creature dies, draw a card.\" Sacrifice it at the beginning of the next end step.)".into()));
    }
    if ability.active_zones.zones.contains(&AbilityZone::Graveyard) {
        tokens.push(RulesTextToken::Text(
            "\nYou may cast this card from your graveyard using its blitz ability.".into(),
        ));
    }
    Ok(tokens)
}

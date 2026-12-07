use super::{
    fragments::mana_cost_tokens,
    token::{RulesTextErrorKind, RulesTextToken},
};
use crate::{
    AbilityDefinition, AbilityKind, AbilityZone, AdditionalCostDefinition, DefinitionCatalog,
    NumberExpr,
};

pub(super) fn render(
    catalog: &DefinitionCatalog,
    ability: &AbilityDefinition,
) -> Result<Vec<RulesTextToken>, RulesTextErrorKind> {
    if ability.kind != AbilityKind::Activated
        || !ability.targets.is_empty()
        || catalog.linked_ability_pair(ability.id).is_none()
    {
        return Err(RulesTextErrorKind::InvalidProgramShape("warp shape"));
    }
    let cost = ability
        .activation
        .as_ref()
        .and_then(|activation| activation.mana_cost)
        .ok_or(RulesTextErrorKind::InvalidProgramShape("warp cost"))?;
    let mut tokens = Vec::new();
    if ability.active_zones.zones.contains(&AbilityZone::Graveyard) {
        tokens.push(RulesTextToken::Text(
            "You may cast this card from your graveyard using its warp ability.\n".to_owned(),
        ));
    }
    let life = match ability.additional_costs.as_slice() {
        [] => None,
        [AdditionalCostDefinition::PayLife(NumberExpr::Constant(life))] => Some(life),
        _ => return Err(RulesTextErrorKind::InvalidProgramShape("warp nonmana cost")),
    };
    tokens.push(RulesTextToken::Text(
        if life.is_some() { "Warp—" } else { "Warp " }.to_owned(),
    ));
    let mana = mana_cost_tokens(catalog, cost)?;
    if mana.is_empty() {
        tokens.push(RulesTextToken::Text("{0}".to_owned()));
    } else {
        tokens.extend(mana);
    }
    if let Some(life) = life {
        tokens.push(RulesTextToken::Text(format!(", Pay {life} life.")));
    }
    Ok(tokens)
}

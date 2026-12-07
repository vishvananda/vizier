//! Emerge's casting contract renders from its typed mana and sacrifice costs.
use super::{RulesTextErrorKind, RulesTextToken, fragments::mana_cost_tokens};
use crate::{
    AbilityDefinition, AbilityKind, AbilityZone, AdditionalCostDefinition, DefinitionCatalog,
    TargetPredicate,
};

pub(super) fn render(
    catalog: &DefinitionCatalog,
    ability: &AbilityDefinition,
    reminder: bool,
) -> Result<Vec<RulesTextToken>, RulesTextErrorKind> {
    let invalid = || RulesTextErrorKind::InvalidProgramShape("emerge casting cost");
    let creature = catalog
        .registries
        .card_types
        .id_for("Creature")
        .ok_or_else(invalid)?;
    if ability.kind != AbilityKind::Activated
        || ability.active_zones.zones != [AbilityZone::Hand]
        || !ability.targets.is_empty()
        || ability.additional_costs
            != [AdditionalCostDefinition::SacrificePermanent(
                TargetPredicate::PermanentTypes(vec![creature]),
            )]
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
    let mut tokens = vec![RulesTextToken::Text("Emerge ".to_owned())];
    let mana = mana_cost_tokens(catalog, cost)?;
    if mana.is_empty() {
        tokens.push(RulesTextToken::Text("{0}".to_owned()));
    } else {
        tokens.extend(mana);
    }
    if reminder {
        tokens.push(RulesTextToken::Text(" (You may cast this spell by sacrificing a creature and paying the emerge cost reduced by that creature's mana value.)".to_owned()));
    }
    Ok(tokens)
}

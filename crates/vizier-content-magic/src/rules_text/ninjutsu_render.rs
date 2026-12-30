//! Render from the typed activation cost and resolution action.
use super::token::{RulesTextErrorKind, RulesTextToken};
use crate::{
    AbilityDefinition, AbilityKind, AbilityZone, AdditionalCostDefinition, DefinitionCatalog,
};
use vizier_rules::{ActionKind, Operation};

pub(super) fn render(
    catalog: &DefinitionCatalog,
    ability: &AbilityDefinition,
    reminder: bool,
) -> Result<Vec<RulesTextToken>, RulesTextErrorKind> {
    let activation = ability
        .activation
        .as_ref()
        .ok_or(RulesTextErrorKind::InvalidProgramShape(
            "ninjutsu activation",
        ))?;
    let program = ability
        .programs
        .resolution
        .and_then(|id| catalog.program(id))
        .ok_or(RulesTextErrorKind::InvalidProgramShape("ninjutsu program"))?;
    let commander = match ability.active_zones.zones.as_slice() {
        [AbilityZone::Hand] => false,
        [AbilityZone::Hand, AbilityZone::Command] => true,
        _ => return Err(RulesTextErrorKind::InvalidProgramShape("ninjutsu shape")),
    };
    if ability.kind != AbilityKind::Activated
        || activation.taps_source
        || activation.source_disposition.leaves_battlefield()
        || ability.additional_costs
            != [AdditionalCostDefinition::RevealSourceReturnUnblockedAttacker]
        || !ability.targets.is_empty()
        || !matches!(
            program.operations.as_slice(),
            [
                Operation::ResolveRegion {
                    kind: vizier_rules::RegionKind::Battlefield,
                    ..
                },
                Operation::ApplyAction {
                    kind: ActionKind::PutTappedAttacking,
                    ..
                },
                Operation::Return
            ]
        )
    {
        return Err(RulesTextErrorKind::InvalidProgramShape("ninjutsu shape"));
    }
    let cost = activation
        .mana_cost
        .ok_or(RulesTextErrorKind::InvalidProgramShape(
            "ninjutsu mana cost",
        ))?;
    let mut cost_tokens = super::fragments::mana_cost_tokens(catalog, cost)?;
    if cost_tokens.is_empty() {
        cost_tokens.push(RulesTextToken::ManaSymbol(crate::ManaSymbol::Generic(0)));
    }
    let keyword = if commander {
        "Commander ninjutsu "
    } else {
        "Ninjutsu "
    };
    let mut tokens = vec![RulesTextToken::Text(keyword.to_owned())];
    tokens.extend(cost_tokens.clone());
    if reminder {
        tokens.push(RulesTextToken::Text(" (".to_owned()));
        tokens.extend(cost_tokens);
        let origin = if commander {
            "your hand or the command zone"
        } else {
            "your hand"
        };
        tokens.push(RulesTextToken::Text(format!(", Return an unblocked attacker you control to hand: Put this card onto the battlefield from {origin} tapped and attacking.)")));
    }
    Ok(tokens)
}

use crate::{AbilityDefinition, AbilityKind, AbilityZone, ActivationTiming, DefinitionCatalog};
use vizier_rules::{ActionKind, Operation};

use super::token::{RulesTextErrorKind, RulesTextToken};

pub(super) fn render(
    catalog: &DefinitionCatalog,
    ability: &AbilityDefinition,
    reminder: bool,
) -> Result<Vec<RulesTextToken>, RulesTextErrorKind> {
    let activation = ability
        .activation
        .as_ref()
        .ok_or(RulesTextErrorKind::InvalidProgramShape(
            "unearth activation",
        ))?;
    let program = ability
        .programs
        .resolution
        .and_then(|id| catalog.program(id))
        .ok_or(RulesTextErrorKind::InvalidProgramShape("unearth program"))?;
    if ability.kind != AbilityKind::Activated
        || ability.active_zones.zones != [AbilityZone::Graveyard]
        || activation.timing != ActivationTiming::Sorcery
        || activation.taps_source
        || !ability.additional_costs.is_empty()
        || !ability.targets.is_empty()
        || !program.operations.iter().any(|operation| {
            matches!(
                operation,
                Operation::ApplyAction {
                    kind: ActionKind::Unearth,
                    ..
                }
            )
        })
    {
        return Err(RulesTextErrorKind::InvalidProgramShape("unearth shape"));
    }
    let cost = activation
        .mana_cost
        .ok_or(RulesTextErrorKind::InvalidProgramShape("unearth mana cost"))?;
    let mut cost_tokens = super::fragments::mana_cost_tokens(catalog, cost)?;
    if cost_tokens.is_empty() {
        cost_tokens.push(RulesTextToken::ManaSymbol(crate::ManaSymbol::Generic(0)));
    }
    let mut tokens = vec![RulesTextToken::Text("Unearth ".to_owned())];
    tokens.extend(cost_tokens.clone());
    if reminder {
        tokens.push(RulesTextToken::Text(" (".to_owned()));
        tokens.extend(cost_tokens);
        tokens.push(RulesTextToken::Text(
            ": Return this card from your graveyard to the battlefield. It gains haste. Exile it at the beginning of the next end step or if it would leave the battlefield. Unearth only as a sorcery.)".to_owned(),
        ));
    }
    Ok(tokens)
}

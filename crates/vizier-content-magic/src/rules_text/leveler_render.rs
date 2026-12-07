//! Printed level symbols and level up are reconstructed from their typed owners.
use super::decode::ProgramDecoder;
use super::token::{RulesTextErrorKind, RulesTextToken, TermCase};
use crate::{AbilityDefinition, AbilityTrait, DefinitionCatalog, StaticOperation};

pub(super) fn render(
    catalog: &DefinitionCatalog,
    ability: &AbilityDefinition,
) -> Result<Option<Vec<RulesTextToken>>, RulesTextErrorKind> {
    let mechanic = catalog
        .registries
        .mechanics
        .get(ability.mechanic)
        .ok_or(RulesTextErrorKind::MissingMechanic)?;
    if mechanic.external_id == "keyword.level_up" {
        return level_up(catalog, ability).map(Some);
    }
    if !matches!(
        mechanic.external_id.as_str(),
        "layout.level_stats" | "layout.level_keywords"
    ) {
        return Ok(None);
    }
    let bad = || RulesTextErrorKind::InvalidProgramShape("level symbol characteristics");
    let [axis] = ability.static_contributions.as_slice() else {
        return Err(bad());
    };
    let operations =
        crate::decode_static_operations(catalog.program(axis.program).ok_or_else(bad)?)
            .map_err(|_| bad())?;
    let mut tokens = Vec::new();
    if mechanic.external_id == "layout.level_stats" {
        let (minimum, maximum) = ability
            .traits
            .iter()
            .find_map(|value| {
                if let AbilityTrait::LevelRange { minimum, maximum } = value {
                    Some((*minimum, *maximum))
                } else {
                    None
                }
            })
            .ok_or_else(bad)?;
        let [StaticOperation::SetConstantBasePowerToughness { power, toughness }] =
            operations.as_slice()
        else {
            return Err(bad());
        };
        tokens.push(RulesTextToken::Text(format!(
            "LEVEL {}\n{power}/{toughness}",
            maximum.map_or_else(
                || format!("{minimum}+"),
                |maximum| format!("{minimum}-{maximum}")
            )
        )));
    } else {
        for (index, operation) in operations.iter().enumerate() {
            let StaticOperation::GrantSelectedKeyword(keyword) = operation else {
                return Err(bad());
            };
            if index > 0 {
                tokens.push(RulesTextToken::Text(", ".to_owned()));
            }
            let id = catalog
                .registries
                .keywords
                .id_for(keyword.oracle_name())
                .ok_or_else(bad)?;
            tokens.push(RulesTextToken::Keyword(
                id,
                if index == 0 {
                    TermCase::Capitalized
                } else {
                    TermCase::Lowercase
                },
            ));
        }
    }
    Ok(Some(tokens))
}
fn level_up(
    catalog: &DefinitionCatalog,
    ability: &AbilityDefinition,
) -> Result<Vec<RulesTextToken>, RulesTextErrorKind> {
    let bad = || RulesTextErrorKind::InvalidProgramShape("level up cost and level counter");
    let activation = ability.activation.as_ref().ok_or_else(bad)?;
    let program = catalog
        .program(ability.programs.resolution.ok_or_else(bad)?)
        .ok_or_else(bad)?;
    let change = ProgramDecoder::new(program)?.counter_change()?;
    if activation.timing != crate::ActivationTiming::Sorcery
        || change.counter != crate::CounterKind::Level
        || change.amount != Some(crate::NumberExpr::Constant(1))
        || !ability.targets.is_empty()
        || activation.taps_source
        || !ability.additional_costs.is_empty()
    {
        return Err(bad());
    }
    let cost = catalog
        .cost(activation.mana_cost.ok_or_else(bad)?)
        .ok_or_else(bad)?;
    let mut tokens = vec![RulesTextToken::Text("Level up ".to_owned())];
    if cost.symbols.is_empty() {
        tokens.push(RulesTextToken::ManaSymbol(crate::ManaSymbol::Generic(0)));
    }
    tokens.extend(cost.symbols.iter().cloned().map(RulesTextToken::ManaSymbol));
    Ok(tokens)
}

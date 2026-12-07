//! Alternative casting procedures with a scheduled effect on the permanent.

use oracle_ir_grammar::model::ir;

use crate::{AbilityAst, AdditionalCostExtension, AdditionalCostSpec, ManaSymbol, NumberExpr};

use super::casting::parsed_mana_symbols;

#[derive(Clone, Copy, PartialEq, Eq)]
enum Kind {
    Warp,
    Blitz,
}

pub(super) fn link_graveyard_permissions(
    abilities: &[ir::Ability],
) -> Result<Vec<Option<usize>>, (usize, &'static str)> {
    let mut links = vec![None; abilities.len()];
    for (index, ability) in abilities.iter().enumerate() {
        let Some(kind) = graveyard_permission(ability) else {
            continue;
        };
        let mut matching = abilities.iter().enumerate().filter_map(|(index, ability)| {
            let (declared, _) = alternative(ability)?;
            (declared == kind).then_some(index)
        });
        let owner = matching
            .next()
            .filter(|owner| matching.next().is_none() && !links.contains(&Some(*owner)))
            .ok_or((
                index,
                "graveyard permission requires one matching alternative cost",
            ))?;
        links[index] = Some(owner);
    }
    Ok(links)
}

pub(super) fn lower(
    ability: &ir::Ability,
    graveyard: bool,
) -> Option<(AbilityAst, &'static str, &'static str)> {
    use ir::{CostPart, Expr::Constant, ObjectFilter};
    let (kind, cost) = alternative(ability)?;
    let (CostPart::Mana(symbols), additional) = cost.parts.split_first()? else {
        return None;
    };
    if symbols.is_empty() {
        return None;
    }
    let mut mana = parsed_mana_symbols(symbols)?;
    let life_cost = |amount| u32::try_from(amount).ok().filter(|life| *life > 0);
    match kind {
        Kind::Warp => {
            if mana.symbols.contains(&ManaSymbol::Variable) {
                return None;
            }
            if mana.symbols == [ManaSymbol::Generic(0)] {
                mana.symbols.clear();
            }
            let life = match additional {
                [] => None,
                [CostPart::Life(Constant(amount))] => Some(life_cost(*amount)?),
                _ => return None,
            };
            Some((
                crate::compiler_warp::ability(mana, life, graveyard),
                "keyword.warp",
                "warp",
            ))
        }
        Kind::Blitz => {
            let additional_costs = match additional {
                [] => Vec::new(),
                [CostPart::Life(Constant(amount))] => vec![AdditionalCostSpec::PayLife(
                    NumberExpr::Constant(i64::from(life_cost(*amount)?)),
                )],
                [
                    CostPart::Discard {
                        count: Constant(1),
                        filter: ObjectFilter::Any,
                        random: false,
                    },
                ] => vec![AdditionalCostSpec::Extension(
                    AdditionalCostExtension::DiscardChosenCard,
                )],
                _ => return None,
            };
            Some((
                crate::compiler_blitz::ability(mana, additional_costs, graveyard),
                "keyword.blitz",
                "blitz",
            ))
        }
    }
}

fn alternative(ability: &ir::Ability) -> Option<(Kind, &ir::Cost)> {
    match ability {
        ir::Ability::WithPresentation { ability, .. } => alternative(ability),
        ir::Ability::Mechanic {
            mechanic,
            cost: Some(cost),
            amount: None,
            filter: None,
        } => Some((
            match mechanic {
                ir::Mechanic::Warp => Kind::Warp,
                ir::Mechanic::Blitz => Kind::Blitz,
                _ => return None,
            },
            cost,
        )),
        _ => None,
    }
}

fn graveyard_permission(ability: &ir::Ability) -> Option<Kind> {
    use ir::{Ability, EventZone::Graveyard, PlayerRef::AbilityController, PlayerRule};
    if let Ability::WithPresentation { ability, .. } = ability {
        return graveyard_permission(ability);
    }
    let Ability::Scoped {
        ability,
        zones,
        condition: None,
    } = ability
    else {
        return None;
    };
    if zones.as_slice() != [Graveyard] {
        return None;
    }
    let Ability::Static {
        kind: ir::StaticKind::Ordinary,
        affected: ir::EffectSubjects::Players(ir::PlayerSet::One(AbilityController)),
        changes,
    } = ability.as_ref()
    else {
        return None;
    };
    let [
        ir::Change::PlayerRule(PlayerRule::PlayPermission {
            cards: ir::ObjectSet::One(ir::ObjectRef::Source),
            origins: ir::CardPlayOrigins(origins),
            action: ir::CardPlayAction::CastSpell,
            filter: ir::ObjectFilter::Any,
            terms: Some(terms),
            cast_effects: None,
            counter_payment: None,
        }),
    ] = changes.as_slice()
    else {
        return None;
    };
    if origins.as_slice() != [Graveyard] {
        return None;
    }
    let ir::PlayCost::Using(keyword) = super::lowering::player_access::plain_play_cost(terms)?
    else {
        return None;
    };
    match keyword {
        ir::CostedKeyword::Warp => Some(Kind::Warp),
        ir::CostedKeyword::Blitz => Some(Kind::Blitz),
        _ => None,
    }
}

//! Match the spell-owned discounts evaluated during casting.

use oracle_ir_grammar::model::{ir, mtg_types::CardType};

use crate::ability_spec::static_effect_ast;
use crate::self_spell_cost_reduction::Basis;
use crate::{EffectCondition, EffectSpec, StaticGenericCostModification};

use super::Lowered;

pub(super) fn lower(rule: &ir::CastingRule) -> Option<Lowered> {
    use ir::{CastingRule, Expr, ObjectFilter, ObjectKind, ObjectRef};

    let (condition, rule) = match rule {
        CastingRule::If { condition, rule } => (Some(condition), rule.as_ref()),
        rule => (None, rule),
    };
    let CastingRule::ReduceCost(reductions) = rule else {
        return None;
    };
    let [
        ir::ManaReduction {
            color: None,
            amount,
        },
    ] = reductions.as_slice()
    else {
        return None;
    };
    let (amount, basis, syntax, mechanic) = match (condition, amount) {
        (None, amount) => scaled_reduction(amount)?,
        (
            Some(ir::Condition::TargetsMatch {
                object: ObjectRef::Source,
                kind: ObjectKind::Permanent,
                filter: ObjectFilter::AllOf(filters),
            }),
            Expr::Constant(amount),
        ) if matches!(
            filters.as_slice(),
            [
                ObjectFilter::CardType(CardType::Creature),
                ObjectFilter::Tapped
            ] | [
                ObjectFilter::Tapped,
                ObjectFilter::CardType(CardType::Creature)
            ]
        ) =>
        {
            (
                positive(*amount)?,
                Basis::TargetsTappedCreature,
                "static.self_spell_cost_reduction_tapped_target",
                "cost.reduction.self_if_targets_tapped_creature",
            )
        }
        (Some(condition), Expr::Constant(amount)) if controller_attacked(condition) => {
            return Some((
                static_effect_ast(EffectSpec::SelfSpellCostReductionIfBargained {
                    amount: positive(*amount)?,
                    basis: Basis::ControllerAttacked,
                }),
                "static.raid_cost_reduction",
                "cost.reduction.self_if_controller_attacked",
            ));
        }
        (Some(condition), Expr::Constant(amount))
            if super::bargain::is_bargained_source(condition) =>
        {
            return Some(crate::compiler_bargain::discount(positive(*amount)?));
        }
        (Some(condition), Expr::Constant(amount)) => {
            return corrupted(condition, positive(*amount)?);
        }
        _ => return None,
    };
    Some((
        static_effect_ast(EffectSpec::SpellCostReduction { amount, basis }),
        syntax,
        mechanic,
    ))
}

fn scaled_reduction(amount: &ir::Expr) -> Option<(u32, Basis, &'static str, &'static str)> {
    use ir::{Expr, ObjectFilter, ObjectKind, ObjectSet, PlayerRef, PlayerSet};

    let (amount, basis) = match amount {
        Expr::Multiply(left, right) => match (left.as_ref(), right.as_ref()) {
            (Expr::Constant(amount), basis) | (basis, Expr::Constant(amount)) => {
                (positive(*amount)?, basis)
            }
            _ => return None,
        },
        basis => (1, basis),
    };
    let (basis, syntax, mechanic) = match basis {
        Expr::PartySize(PlayerRef::AbilityController) => {
            (Basis::Party, "static.party_cost", "party.cost")
        }
        Expr::CountObjects(objects)
            if matches!(
                objects.as_ref(),
                ObjectSet::Zone {
                    kind: ObjectKind::Card,
                    scope: ir::ZoneScope::Players {
                        zone: ir::EventZone::Graveyard,
                        players: PlayerSet::One(PlayerRef::AbilityController),
                    },
                    filter: ObjectFilter::CardType(CardType::Creature),
                }
            ) =>
        {
            (
                Basis::GraveyardCreatures,
                "static.self_spell_cost_per_graveyard_creature",
                "cost.self_per_graveyard_creature",
            )
        }
        basis if amount == 1 && super::characteristics::controlled_color_count(basis) => {
            (Basis::ControlledColors, "static.vivid_cost", "vivid.cost")
        }
        _ => return None,
    };
    Some((amount, basis, syntax, mechanic))
}

fn positive(value: i64) -> Option<u32> {
    u32::try_from(value).ok().filter(|&amount| amount > 0)
}

fn controller_attacked(condition: &ir::Condition) -> bool {
    matches!(condition,
        ir::Condition::Compare {
            left: ir::Expr::EventHistory { event, window: ir::HistoryWindow::ThisTurn, measure: ir::HistoryMeasure::Occurrences },
            test: ir::NumberTest::Compare { comparison: ir::Comparison::GreaterOrEqual, value: ir::Expr::Constant(1) },
        } if matches!(event.as_ref(), ir::EventSpec::Player {
            event: ir::PlayerEvent::Attacks,
            players: ir::PlayerSet::One(ir::PlayerRef::AbilityController),
            objects: None,
        })
    )
}

fn corrupted(condition: &ir::Condition, amount: u32) -> Option<Lowered> {
    let condition @ EffectCondition::OpponentCountersAtLeast(_) =
        super::conditions::lower(condition)?
    else {
        return None;
    };
    Some((
        static_effect_ast(EffectSpec::Conditional {
            condition,
            effect: Box::new(EffectSpec::StaticSpellCostIncrease {
                color: None,
                modification: StaticGenericCostModification::Reduce {
                    amount,
                    minimum_total_mana: 0,
                },
            }),
            otherwise: None,
        }),
        "static.corrupted_cost",
        "cost.reduction.self_if_opponent_counters",
    ))
}

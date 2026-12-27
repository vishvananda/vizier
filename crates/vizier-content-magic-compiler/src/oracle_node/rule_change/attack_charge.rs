//! "Creatures can't attack you unless their controller pays {N} for each of
//! those creatures" (rules 508.1h-j). "You" is the controller of the source
//! of the static ability, and the declaring player pays.
//!
//! The engine charges each declared attacker by the player or planeswalker it
//! attacks, in the payment that the declaration already makes.
//!
//! Work: one test of the printed defenders.
#![forbid(clippy::wildcard_enum_match_arm)]

use oracle_ir_grammar::model::{ir, mtg_types::CardType};
use vizier_rules::CombatCostUnit;

use super::{Rule, TYPE, gap};
use crate::oracle_node::context::{Lowered, Lowering};

/// Whether the printed defenders are the controller, their planeswalkers or
/// both: the two flags of the charge. `None` is another set of defenders.
pub(super) fn charged_defenders(defenders: &ir::AttackDefenders) -> Option<(bool, bool)> {
    let you = |players: &ir::PlayerSet| {
        matches!(
            players,
            ir::PlayerSet::One(ir::PlayerRef::AbilityController)
        )
    };
    match defenders {
        ir::AttackDefenders::Players(players) => you(players).then_some((true, false)),
        ir::AttackDefenders::PlayersAndPlaneswalkers(players) => {
            you(players).then_some((true, true))
        }
        ir::AttackDefenders::Objects(filter) => your_planeswalkers(filter).then_some((false, true)),
        ir::AttackDefenders::Any
        | ir::AttackDefenders::PlayersAttackedAlone(_)
        | ir::AttackDefenders::DefendingPlayers(_) => None,
    }
}

/// "Planeswalkers you control", and nothing narrower.
fn your_planeswalkers(filter: &ir::ObjectFilter) -> bool {
    let ir::ObjectFilter::AllOf(filters) = filter else {
        return false;
    };
    matches!(
        filters.as_slice(),
        [
            ir::ObjectFilter::CardType(CardType::Planeswalker),
            ir::ObjectFilter::ControlledBy(ir::PlayerSet::One(ir::PlayerRef::AbilityController)),
        ]
    )
}

pub(super) fn lower(
    lowering: &mut Lowering,
    rule: &ir::RuleChange,
    action: &ir::ObjectAction,
    defenders: &ir::AttackDefenders,
    cost: &ir::Cost,
) -> Lowered<Rule> {
    if let Some((player, planeswalkers)) = charged_defenders(defenders)
        && let [ir::CostPart::Mana(mana)] = cost.parts.as_slice()
        && let [ir::ManaSymbol::Generic(amount)] = mana.as_slice()
        && *amount > 0
    {
        return Ok(Rule::CantAttackControllerUnlessPaid {
            cost: *amount,
            player,
            planeswalkers,
        });
    }
    Err(lowering.refuse(TYPE, rule, gap::cost(action, &cost.parts)))
}

/// "Can't block creatures you control unless their controller pays 1 life for
/// each blocking creature they control" (rules 509.1d-f).
pub(super) fn lower_block(
    lowering: &mut Lowering,
    rule: &ir::RuleChange,
    action: &ir::ObjectAction,
    cost: &ir::Cost,
) -> Lowered<Rule> {
    let life = if let [ir::CostPart::Life(ir::Expr::Constant(life))] = cost.parts.as_slice() {
        u32::try_from(*life).ok().filter(|life| *life > 0)
    } else {
        None
    };
    life.map(|amount| Rule::CantBlockControllersCreaturesUnlessPaid {
        amount,
        unit: CombatCostUnit::Life,
    })
    .ok_or_else(|| lowering.refuse(TYPE, rule, gap::cost(action, &cost.parts)))
}

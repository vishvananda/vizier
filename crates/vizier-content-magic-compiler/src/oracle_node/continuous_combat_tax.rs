//! "This turn, creatures can't attack unless their controller pays {X} for
//! each attacking creature they control" (rules 508.1h and 509.1d). The
//! effect states the cost for each creature of its set. Its amount is fixed
//! as the effect starts (rule 608.2h), and the engine asks for it as
//! attackers or blockers are declared (rules 508.1g and 509.1e).
#![forbid(clippy::wildcard_enum_match_arm)]

use oracle_ir_grammar::model::ir;
use vizier_rules::{CombatCostUnit, CombatTax, Register, ValueType};

use super::{Effect, live};
use crate::oracle_node::bindings::Scope;
use crate::oracle_node::context::{Lowered, Lowering, NodeCapability};
use crate::oracle_node::values;

/// The declaration that the cost is for.
fn declaration(action: &ir::ObjectAction) -> Option<CombatTax> {
    let you = |players: &ir::PlayerSet| {
        matches!(
            players,
            ir::PlayerSet::One(ir::PlayerRef::AbilityController)
        )
    };
    if matches!(action, ir::ObjectAction::Block(ir::ObjectFilter::Any)) {
        return Some(CombatTax::Block);
    }
    let ir::ObjectAction::Attack(defenders) = action else {
        return None;
    };
    match defenders {
        ir::AttackDefenders::Any => Some(CombatTax::Attack),
        ir::AttackDefenders::Players(players) => {
            you(players).then_some(CombatTax::AttackController)
        }
        ir::AttackDefenders::PlayersAndPlaneswalkers(players) => {
            you(players).then_some(CombatTax::AttackControllerOrPlaneswalkers)
        }
        ir::AttackDefenders::PlayersAttackedAlone(..)
        | ir::AttackDefenders::DefendingPlayers(..)
        | ir::AttackDefenders::Objects(..) => None,
    }
}

/// The cost for one creature: what it is paid in, and its amount in a
/// register.
fn amount(
    lowering: &mut Lowering,
    scope: &mut Scope,
    cost: &ir::Cost,
) -> Option<(CombatCostUnit, Lowered<Register>)> {
    let [part] = cost.parts.as_slice() else {
        return None;
    };
    let mut unit = CombatCostUnit::GenericMana;
    let value = if let ir::CostPart::Life(life @ ir::Expr::Constant(_)) = part {
        unit = CombatCostUnit::Life;
        life.clone()
    } else if let ir::CostPart::Mana(mana) = part {
        match mana.as_slice() {
            [ir::ManaSymbol::Generic(amount)] => ir::Expr::Constant(i64::from(*amount)),
            [ir::ManaSymbol::X] => ir::Expr::AnnouncedX,
            _ => return None,
        }
    } else if let ir::CostPart::ManaWithX {
        mana,
        x: Some(value),
    } = part
        && matches!(mana.as_slice(), [ir::ManaSymbol::X])
    {
        value.clone()
    } else {
        return None;
    };
    Some((unit, values::lower_int(lowering, scope, &value)))
}

pub(super) fn create(
    lowering: &mut Lowering,
    scope: &mut Scope,
    operation: &ir::Operation,
    effect: &Effect<'_>,
    (action, cost): (&ir::ObjectAction, &ir::Cost),
) -> Lowered<()> {
    let refuse = |lowering: &mut Lowering| {
        lowering.refuse(
            "Cost",
            cost,
            NodeCapability::Engine("this cost of a declaration for a duration"),
        )
    };
    let Some(tax) = declaration(action) else {
        return Err(refuse(lowering));
    };
    let Some((unit, amount)) = amount(lowering, scope, cost) else {
        return Err(refuse(lowering));
    };
    let amount = amount?;
    if amount.value_type != ValueType::Int {
        return Err(refuse(lowering));
    }
    live::create_tax(lowering, scope, operation, effect, (tax, unit), amount)
}

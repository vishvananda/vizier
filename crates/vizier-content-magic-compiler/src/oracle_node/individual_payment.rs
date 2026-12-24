//! "... deals damage to that player unless they pay {C} or {N}", for each
//! player of an upkeep-like trigger. Each player in turn order pays the colored
//! or the generic cost or declines (rules 101.4 and 118.12a), and one event
//! deals the damage to all who declined (rule 608.2e).
//!
//! The engine pays these in one native payment. That payment is the only one
//! whose `PlayerView` export holds an order of prevention effects for the damage
//! after the answers (rule 616.1). The loop of single payments has no such
//! export, so this shape stays with the native payment.
//!
//! Work: one program of fixed size.
#![forbid(clippy::wildcard_enum_match_arm)]

use oracle_ir_grammar::model::ir;

use super::bindings::{Extent, Resolution, Scope};
use super::context::{Lowered, Lowering, NodeCapability};

/// The two instructions of the shape, at the start of a trigger. `None` is
/// every other program.
pub(super) fn lower(
    lowering: &mut Lowering,
    scope: &mut Scope,
    instructions: &[ir::Instruction],
) -> Option<Lowered<()>> {
    if scope.resolution != Resolution::Triggered
        || scope.extent != Extent::Whole
        || scope.optional_resolution
        || scope.payment.is_some()
        || scope.loop_player.is_some()
        || scope.bindings.announces()
        || !scope.emitter.body_is_empty()
    {
        return None;
    }
    let [
        ir::Instruction::ForEachPlayer {
            players: ir::PlayerSet::All,
            binding,
            starting_with: None,
            in_chosen_direction: false,
            body,
        },
        damage @ ir::Instruction::Effect {
            operation:
                ir::Operation::DealDamage {
                    source: ir::ObjectRef::Source,
                    recipients: ir::Recipients::Players(unpaid),
                    amount: ir::Expr::Constant(amount @ 1..),
                    rider: None,
                    additional,
                    preventable: true,
                },
            ..
        },
    ] = instructions
    else {
        return None;
    };
    let (receipt, color, generic) = either_cost(binding.0, body)?;
    if !additional.is_empty() || !declined(unpaid, receipt) {
        return None;
    }
    Some(native(lowering, scope, damage, *amount, color, generic))
}

/// The receipt of a body that only offers its player one colored mana or a
/// generic cost.
fn either_cost(binding: u32, body: &ir::Program) -> Option<(u32, &ir::ManaColor, u32)> {
    let [
        ir::Instruction::Effect {
            result,
            operation:
                ir::Operation::PayCost {
                    player: ir::PlayerRef::Bound(payer),
                    cost,
                    optional: true,
                },
        },
    ] = body.instructions.as_slice()
    else {
        return None;
    };
    let [ir::CostPart::Choice(alternatives)] = cost.parts.as_slice() else {
        return None;
    };
    let [colored, generic] = alternatives.as_slice() else {
        return None;
    };
    let [ir::CostPart::Mana(colors)] = colored.parts.as_slice() else {
        return None;
    };
    let [ir::ManaSymbol::Color(color)] = colors.as_slice() else {
        return None;
    };
    let [ir::CostPart::Mana(generics)] = generic.parts.as_slice() else {
        return None;
    };
    let [ir::ManaSymbol::Generic(amount @ 1..)] = generics.as_slice() else {
        return None;
    };
    (payer.0 == binding).then_some((result.0, color, *amount))
}

/// Whether the set is the players who did not pay.
fn declined(players: &ir::PlayerSet, receipt: u32) -> bool {
    let ir::PlayerSet::Intersection(parts) = players else {
        return false;
    };
    let [
        ir::PlayerSet::All,
        ir::PlayerSet::Matching { binding, condition },
    ] = parts.as_slice()
    else {
        return false;
    };
    let ir::Condition::Not(condition) = condition.as_ref() else {
        return false;
    };
    matches!(condition.as_ref(), ir::Condition::PlayerPaymentChosen {
        player: ir::PlayerRef::Bound(player), result,
    } if player.0 == binding.0 && result.0 == receipt)
}

fn native(
    lowering: &mut Lowering,
    scope: &mut Scope,
    damage: &ir::Instruction,
    amount: i64,
    color: &ir::ManaColor,
    generic: u32,
) -> Lowered<()> {
    let kind = super::vocabulary::mana_kind(lowering, color)?;
    let colored = crate::ManaCostExpr {
        symbols: vec![crate::ManaSymbol::Kind(kind)],
    };
    let alternate = crate::ManaCostExpr {
        symbols: vec![crate::ManaSymbol::Generic(generic)],
    };
    let program = crate::compiler_effects::each_player_damage_unless_paid_trigger(
        amount, &colored, &alternate,
    );
    if kind == crate::ManaKind::Colorless
        || !program.is_some_and(|program| scope.emitter.emit_sole_program(program))
    {
        return Err(lowering.refuse(
            "Instruction",
            damage,
            NodeCapability::Slot("individual payment program context"),
        ));
    }
    Ok(())
}

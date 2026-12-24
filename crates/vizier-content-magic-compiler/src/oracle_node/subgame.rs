//! Bind the subgame participants and their individual aftermath operations.
use super::{
    bindings::Scope,
    context::{Lowered, Lowering, NodeCapability},
};
use oracle_ir_grammar::model::ir;

pub(super) fn finish(
    lowering: &mut Lowering,
    scope: &Scope,
    program: &ir::Program,
    untargeted_spell: bool,
) -> Lowered<Option<crate::ResolutionSubgameDefinition>> {
    match scope.subgame {
        Some((_, Some(players), true)) if untargeted_spell => {
            Ok(Some(crate::ResolutionSubgameDefinition {
                decks: crate::SubgameDeckSource::Libraries,
                result_players: players,
            }))
        }
        Some(_) => Err(lowering.refuse(
            "Program",
            program,
            NodeCapability::Binding("complete subgame aftermath"),
        )),
        None => Ok(None),
    }
}

/// Bind the fractional loss to the player selected by the subgame result.
pub(super) fn loss(
    lowering: &mut Lowering,
    scope: &mut Scope,
    operation: &ir::Operation,
    players: &ir::PlayerSet,
    amount: &ir::Expr,
) -> Lowered<()> {
    let Some((binding, player)) = scope.loop_player else {
        return Err(lowering.refuse(
            "Operation",
            operation,
            NodeCapability::Binding("subgame player"),
        ));
    };
    let ir::Expr::Divide {
        numerator,
        denominator,
        rounding,
    } = amount
    else {
        return Err(lowering.refuse(
            "Expr",
            amount,
            NodeCapability::Slot("subgame life fraction"),
        ));
    };
    let ir::Expr::Constant(divisor @ (2 | 3)) = denominator.as_ref() else {
        return Err(lowering.refuse("Expr", amount, NodeCapability::Slot("subgame life divisor")));
    };
    if !matches!(players, ir::PlayerSet::One(ir::PlayerRef::Bound(id)) if id.0 == binding)
        || !matches!(numerator.as_ref(), ir::Expr::PlayerNumber { player: ir::PlayerRef::Bound(id), number: ir::PlayerNumber::Life } if id.0 == binding)
    {
        return Err(lowering.refuse(
            "Operation",
            operation,
            NodeCapability::Binding("subgame life recipient"),
        ));
    }
    let rounding = match rounding {
        ir::Rounding::Up => vizier_rules::IntegerDivisionRounding::Ceiling,
        ir::Rounding::Down => vizier_rules::IntegerDivisionRounding::Floor,
    };
    let divisor = u16::try_from(*divisor).expect("bounded positive divisor");
    if vizier_content_magic::life_fraction_phrase(divisor, rounding).is_none() {
        return Err(lowering.refuse(
            "Expr",
            amount,
            NodeCapability::Slot("subgame life fraction"),
        ));
    }
    let first = scope.emitter.register(vizier_rules::ValueType::Int);
    for _ in 1..6 {
        let _ = scope.emitter.register(vizier_rules::ValueType::Int);
    }
    scope.emitter.require(vizier_rules::Capability::StateQuery);
    scope
        .emitter
        .require(vizier_rules::Capability::LifeChangeProposal);
    for op in crate::life_fraction::loss_operations(player, first.index, divisor, rounding) {
        scope.emitter.push(op);
    }
    if let Some((_, _, complete)) = &mut scope.subgame {
        *complete = true;
    }
    Ok(())
}

//! "That player may draw up to N cards": the player names a number from zero
//! to N as the instruction is performed (rule 608.2d), then draws that many
//! cards (rule 121.2).
//!
//! Work: one choice among N + 1 numbers, then N draws at most.

use vizier_rules::{BRANCH_OPTIONS, Capability, ProposalKind};

use super::super::resolution_choice;
use super::{Lowered, Lowering, NodeCapability, Scope, ir, players, propose};

pub(super) fn lower(
    lowering: &mut Lowering,
    scope: &mut Scope,
    operation: &ir::Operation,
) -> Lowered<()> {
    let ir::Operation::DrawUpTo {
        players: drawing,
        amount,
    } = operation
    else {
        return Err(lowering.refuse(
            "Operation",
            operation,
            NodeCapability::Slot("chosen number of draws"),
        ));
    };
    let ir::PlayerSet::One(player) = drawing else {
        return Err(lowering.refuse(
            "Operation",
            operation,
            NodeCapability::Engine("a number of draws chosen by several players"),
        ));
    };
    let player = lowering.field("players", |lowering| {
        players::lower_player(lowering, scope, player)
    })?;
    for_player(lowering, scope, player, amount)
}

/// The chooser may be a player locked in when a delayed trigger was created.
pub(in crate::oracle_node) fn for_player(
    lowering: &mut Lowering,
    scope: &mut Scope,
    player: vizier_rules::Register,
    amount: &ir::Expr,
) -> Lowered<()> {
    // The options of one choice are the numbers from zero.
    let options = if let ir::Expr::Constant(most) = amount {
        u8::try_from(*most)
            .ok()
            .and_then(|most| most.checked_add(1))
            .filter(|options| BRANCH_OPTIONS.contains(options))
    } else {
        None
    };
    let Some(options) = options else {
        return Err(lowering.refuse(
            "Expr",
            amount,
            NodeCapability::Engine("a chosen number beyond the options of one choice"),
        ));
    };
    let number = resolution_choice::ask(scope, player, options);
    propose(
        scope,
        ProposalKind::Draw,
        Capability::DrawProposal,
        &[player, number],
    );
    Ok(())
}

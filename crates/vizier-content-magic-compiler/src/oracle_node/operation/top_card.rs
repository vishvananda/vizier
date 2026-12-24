//! The top card of one library: a reveal of it, and its move when it passes a
//! filter. The card stays in the library until the move (CR 701.20).

use super::{
    Capability, Lowered, Lowering, MAXIMUM_BOUNDED_ITEMS, NodeCapability, ProposalKind, RegionKind,
    Register, Scope, ir, movement, objects, players, propose,
};

/// The top cards of the library of `player`, one card at most.
fn top(scope: &mut Scope, player: Register) -> Register {
    let library = movement::resolve_region(scope, RegionKind::Library, Some(player));
    let one = scope.emitter.constant(1);
    objects::top_cards(scope, library, one, 1)
}

fn show(scope: &mut Scope, cards: Register) {
    let viewers = players::turn_order(scope);
    propose(
        scope,
        ProposalKind::Reveal,
        Capability::RevealProposal,
        &[cards, viewers],
    );
}

/// Reveal the top card of one player's library to all players.
pub(super) fn reveal(
    lowering: &mut Lowering,
    scope: &mut Scope,
    operation: &ir::Operation,
    revealed: &ir::ObjectSet,
) -> Lowered<()> {
    let Ok((owner, 1)) = objects::prefix(revealed) else {
        return Err(lowering.refuse(
            "Operation",
            operation,
            NodeCapability::Engine("cost that reveals more than the top card"),
        ));
    };
    let player = players::lower_player(lowering, scope, owner)?;
    let card = top(scope, player);
    show(scope, card);
    Ok(())
}

/// Move the top card of the actor's library if `cards` admits it. The card
/// that the move reveals is the card that moves; "reveal the top card" is an
/// instruction of its own.
pub(super) fn move_matching(
    lowering: &mut Lowering,
    scope: &mut Scope,
    actor: &ir::PlayerSet,
    cards: &ir::ObjectFilter,
    revealed: bool,
    destination: &ir::MovementDestination,
) -> Lowered<()> {
    let player = lowering.field("actor", |lowering| {
        players::lower_single_player(lowering, scope, actor)
    })?;
    let test = lowering.field("cards", |lowering| {
        objects::graveyard_filter(lowering, scope, cards)
    })?;
    let card = top(scope, player);
    let card = objects::select_matching(lowering, scope, card, MAXIMUM_BOUNDED_ITEMS, test)?;
    if revealed {
        show(scope, card);
    }
    // The movement owner reads the card as a selection that no instruction
    // result can name.
    let key = u32::MAX;
    let earlier = scope.selections.insert(key, (card, 1));
    let lowered = super::move_objects(
        lowering,
        scope,
        &ir::Operation::Move {
            objects: ir::ObjectSet::Selected(ir::ResultId(key)),
            destination: destination.clone(),
            qualifiers: Vec::new(),
        },
        &ir::ObjectSet::Selected(ir::ResultId(key)),
        destination,
        &[],
    );
    match earlier {
        Some(earlier) => scope.selections.insert(key, earlier),
        None => scope.selections.remove(&key),
    };
    lowered
}

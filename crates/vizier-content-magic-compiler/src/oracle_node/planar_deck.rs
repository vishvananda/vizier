//! Instructions on the cards of a planar deck: "reveal cards from the top of
//! your planar deck until you reveal N plane cards" and what the player then
//! does with them (rules 701.20, 701.31 and 901.3).
//!
//! The walk is that of a library: every card from the top through the Nth
//! plane card, or the whole deck when it holds fewer.
//!
//! Work: one pass over the deck.
#![forbid(clippy::wildcard_enum_match_arm)]

use oracle_ir_grammar::model::ir;
use vizier_rules::{
    ActionKind, Capability, Operation, RegionKind, Register, SelectorKind, ValueType,
};

use super::bindings::Scope;
use super::context::{Lowered, Lowering};
use super::operation::apply;
use super::{card_sets, choose_domain, keyword_action, movement, values};
use crate::MAXIMUM_BOUNDED_ITEMS;

/// The numbers of `ActionKind::PlanarDeckCards`.
const PLANESWALK: i64 = 1;
const PLANESWALK_AND_STAY: i64 = 2;
const TOP: i64 = 3;
const BOTTOM: i64 = 4;
const BOTTOM_AT_RANDOM: i64 = 5;

/// Planeswalk to the first `count` plane cards of the deck of the actor, then
/// put the other revealed cards on the bottom in any order. With `stay` the
/// player does not planeswalk away from any plane.
pub(super) fn planeswalk_to_revealed(
    lowering: &mut Lowering,
    scope: &mut Scope,
    actor: &ir::PlayerSet,
    count: &ir::Expr,
    stay: bool,
) -> Lowered<()> {
    let owner = keyword_action::single_actor(lowering, scope, actor)?;
    let amount = lowering.field("amount", |lowering| {
        values::nonnegative(lowering, scope, count)
    })?;
    let walk = walk(scope, owner, amount);
    let act = scope.emitter.constant(if stay {
        PLANESWALK_AND_STAY
    } else {
        PLANESWALK
    });
    cards(scope, owner, walk.planes, act);
    let rest = choose_domain::without(scope, walk.revealed, walk.planes);
    bottom_in_any_order(scope, owner, rest);
    Ok(())
}

/// Show the cards of the deck of the actor through the `count`th plane card,
/// put one of those planes on top, and put the other revealed cards on the
/// bottom in a random order.
pub(super) fn put_a_plane_on_top(
    lowering: &mut Lowering,
    scope: &mut Scope,
    actor: &ir::PlayerSet,
    count: &ir::Expr,
) -> Lowered<()> {
    let owner = keyword_action::single_actor(lowering, scope, actor)?;
    let amount = lowering.field("amount", |lowering| {
        values::nonnegative(lowering, scope, count)
    })?;
    let walk = walk(scope, owner, amount);
    let one = scope.emitter.constant(1);
    let chosen = card_sets::select(
        scope,
        &card_sets::Selection {
            test: Vec::new(),
            chooser: owner,
            owner,
            candidates: walk.planes,
            amount: one,
            maximum: 1,
            required: true,
            ordered: false,
            open: None,
            every: None,
        },
    );
    let top = scope.emitter.constant(TOP);
    cards(scope, owner, chosen, top);
    let rest = choose_domain::without(scope, walk.revealed, chosen);
    let random = scope.emitter.constant(BOTTOM_AT_RANDOM);
    cards(scope, owner, rest, random);
    Ok(())
}

struct Walk {
    revealed: Register,
    planes: Register,
}

/// Show the cards of the deck of `owner` through the `amount`th plane card.
fn walk(scope: &mut Scope, owner: Register, amount: Register) -> Walk {
    let region = movement::resolve_region(scope, RegionKind::Command, Some(owner));
    let deck = select(scope, SelectorKind::ObjectsInRegion, vec![region]);
    let held = select(scope, SelectorKind::PlaneCardsInSet, vec![deck]);
    let revealed = select(
        scope,
        SelectorKind::TopObjectsThroughMatch,
        vec![region, held, amount],
    );
    let planes = select(scope, SelectorKind::PlaneCardsInSet, vec![revealed]);
    card_sets::show(scope, revealed);
    Walk { revealed, planes }
}

/// The owner of the deck orders the cards; one card has only one order.
fn bottom_in_any_order(scope: &mut Scope, owner: Register, rest: Register) {
    let amount = scope.emitter.constant(i64::from(MAXIMUM_BOUNDED_ITEMS));
    let ordered = card_sets::select(
        scope,
        &card_sets::Selection {
            test: Vec::new(),
            chooser: owner,
            owner,
            candidates: rest,
            amount,
            maximum: MAXIMUM_BOUNDED_ITEMS,
            required: true,
            ordered: true,
            open: None,
            every: None,
        },
    );
    let act = scope.emitter.constant(BOTTOM);
    cards(scope, owner, ordered, act);
}

fn cards(scope: &mut Scope, owner: Register, cards: Register, act: Register) {
    apply(
        scope,
        ActionKind::PlanarDeckCards,
        vec![owner, cards, act],
        MAXIMUM_BOUNDED_ITEMS,
    );
}

fn select(scope: &mut Scope, selector: SelectorKind, inputs: Vec<Register>) -> Register {
    scope.emitter.require(Capability::CandidateSelection);
    scope.emitter.require(Capability::RegionQuery);
    let out = scope.emitter.register(ValueType::ObjectSet);
    scope.emitter.push(Operation::Select {
        out,
        selector,
        inputs,
        maximum: MAXIMUM_BOUNDED_ITEMS,
    });
    out
}

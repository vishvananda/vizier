//! The one object that an earlier instruction of the same resolution chose or
//! moved, when a later instruction names it by that instruction's result.
#![forbid(clippy::wildcard_enum_match_arm)]

use oracle_ir_grammar::model::ir;
use vizier_rules::{MAXIMUM_BOUNDED_ITEMS, RegionKind, Register};

use super::bindings::Scope;
use super::objects::in_region;

/// Whether an earlier instruction of this program chose or moved the objects
/// of `result`.
pub(super) fn produced(scope: &Scope, result: u32) -> bool {
    scope.chosen_results.contains(&result)
        || scope.moved_objects.contains_key(&result)
        || scope.transition_producers.contains(&result)
        || scope.battlefield_transition_producers.contains_key(&result)
        || scope.receipts.contains_key(&result)
        || super::performed::made_one(scope, result)
}

/// The set of at most one object that `object` names.
///
/// A choice made on resolution names the chosen object (rule 608.2d). A move
/// names the new object that it put into the zone the instruction states, and
/// only while that object stays there (rule 400.7). The set is empty when the
/// choice or the move did not happen, so the instruction then does nothing to
/// anything (rule 609.3).
///
/// A move of one announced object, or a noted move of at most one object into
/// a public zone, is bound here. A melded or merged permanent can put more
/// than one card into exile; the set then holds each of them (rule 712.21).
/// A creation or an entry of one object that no such move describes is read
/// from the running total of entries. A choice of one card is the card while
/// nothing has changed the game. Every other producer gives `None`.
pub(super) fn one(scope: &mut Scope, object: &ir::ObjectRef) -> Option<Register> {
    let ir::ObjectRef::Result {
        result,
        phase: ir::ObjectPhase::After,
        index: 0,
    } = object
    else {
        return None;
    };
    let result = result.0;
    if scope.chosen_results.contains(&result) {
        return match scope.selections.get(&result).copied() {
            Some((chosen, 1)) => Some(chosen),
            Some(_) | None => None,
        };
    }
    // A milled card is found in the public zone that it went to, also when a
    // replacement sent it to another one (rules 400.7j and 701.17c).
    if let Some(card) = super::move_results::milled_card(scope, result) {
        return Some(card);
    }
    // A return of the cards of an earlier move reports its arrivals as it
    // is lowered. It names one card when it moved at most one.
    if let Some(&(arrivals, _)) = scope.transitions_after.get(&result)
        && super::receipt::moved_at_most_one(scope, result)
        && let Some(region) = super::receipt::destination(scope, result)
    {
        return Some(in_region(scope, arrivals, 1, region));
    }
    let moved = match scope.moved_objects.get(&result).copied() {
        Some(moved) => Some(moved),
        None => bind_move(scope, result).or_else(|| noted_move(scope, result)),
    };
    let Some((arrivals, region)) = moved else {
        return super::performed::one_entry(scope, result)
            .or_else(|| super::performed::one_conjured(scope, result))
            .or_else(|| still_chosen(scope, result));
    };
    // Each player has a hand, so no one region holds the arrivals. A card
    // that left the hand is a new object and nothing happens to it (rule
    // 400.7).
    if region == RegionKind::Hand {
        return Some(arrivals);
    }
    let bound = if scope.moved_permanents.contains(&result) {
        MAXIMUM_BOUNDED_ITEMS
    } else {
        1
    };
    // A graveyard belongs to one player, and the arrivals name the cards
    // themselves. A card that left is a new object (rule 400.7).
    if region == RegionKind::Graveyard {
        return Some(arrivals);
    }
    Some(in_region(scope, arrivals, bound, region))
}

/// The one card that a choice of this result took, such as a card in a hand
/// that a later instruction changes. Nothing since the choice may have moved
/// an object.
fn still_chosen(scope: &Scope, result: u32) -> Option<Register> {
    let (chosen, maximum) = scope.selections.get(&result).copied()?;
    (maximum == 1 && scope.emitter.unchanged_since(chosen)).then_some(chosen)
}

/// Turn the remembered move of this result into one that reports the new
/// object, once. Returns the arrivals and the zone that the move names.
fn bind_move(scope: &mut Scope, result: u32) -> Option<(Register, RegionKind)> {
    if scope.transitions_after.contains_key(&result) {
        return None;
    }
    let region = if scope.battlefield_transition_producers.contains_key(&result) {
        RegionKind::Battlefield
    } else if scope.transition_producers.contains(&result) {
        RegionKind::Exile
    } else {
        return None;
    };
    let target = scope.emitter.pending_move_subject(result)?;
    let card = scope.bindings.card_targets.contains(&target)
        || scope
            .bindings
            .controller_graveyard_targets
            .contains(&target)
        || scope.bindings.returnable_creatures.contains(&target);
    // Whatever one object is exiled, the instruction still finds the new
    // object there (rule 400.7j).
    if !(card || region == RegionKind::Exile) {
        return None;
    }
    let arrivals = scope.emitter.bind_move_arrivals(result)?;
    if !card {
        scope.moved_permanents.insert(result);
    }
    // Later readers of this result share the binding. It does not join
    // `transitions_after`: a delayed move reads that map as its exiled set.
    scope.moved_objects.insert(result, (arrivals, region));
    Some((arrivals, region))
}

/// The one object of a noted move. A move of a set names no "that card".
fn noted_move(scope: &mut Scope, result: u32) -> Option<(Register, RegionKind)> {
    // A remembered move of one target is bound as a pending move. A move
    // of the cards of an earlier instruction is no such move.
    if scope.transitions_after.contains_key(&result)
        || (scope.emitter.pending_move_subject(result).is_some()
            && (scope.transition_producers.contains(&result)
                || scope.battlefield_transition_producers.contains_key(&result)))
    {
        return None;
    }
    let arrivals = super::receipt::arrivals(scope, result)
        .or_else(|| super::receipt::found_arrivals(scope, result))?;
    arrivals.one.then_some((arrivals.set, arrivals.zone))
}

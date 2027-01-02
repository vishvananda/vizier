//! "Reveal cards from the top of your library until you reveal N cards that
//! ..." (CR 701.20): one walk of one library from the top, through the Nth
//! card that the description admits, or through the whole library when it
//! holds fewer.
//!
//! The walk records two sets: all revealed cards, which later instructions
//! read as looked-at cards, and the admitted ones, which "that card" names.
//! The instruction moves no card. The owner of each later instruction lowers
//! its move, order or shuffle.
//!
//! Work: one pass over the library for the description, one walk of the top
//! cards that the text reveals, and one pass over those.
#![forbid(clippy::wildcard_enum_match_arm)]

use oracle_ir_grammar::model::ir;
use vizier_rules::{Capability, Operation, RegionKind, Register, SelectorKind, ValueType};

use super::bindings::Scope;
use super::context::{Lowered, Lowering, NodeCapability};
use super::{card_choice, card_sets, movement, object_loop, objects, players, scan, values};
use crate::MAXIMUM_BOUNDED_ITEMS;

pub(super) fn lower(
    lowering: &mut Lowering,
    scope: &mut Scope,
    operation: &ir::Operation,
) -> Lowered<()> {
    let ir::Operation::RevealUntil { filter, count, .. } = operation else {
        unreachable!("dispatched library walk")
    };
    // The loop over players owns a walk in each of their libraries.
    if scope.loop_player.is_some() {
        return Err(lowering.refuse(
            "Operation",
            operation,
            NodeCapability::Engine("library walk within a loop"),
        ));
    }
    // "Shares a card type with it": the player chooses which of their objects
    // to replace first (rule 608.2c). No decision asks for that order.
    if let Some((binding, _)) = scope.loop_object
        && !object_loop::asks_only_players(filter, binding)
    {
        return Err(lowering.refuse(
            "Operation",
            operation,
            NodeCapability::Engine("order of the objects of one player in a loop"),
        ));
    }
    if !scan::order_committed(scope, false) {
        return Err(lowering.refuse(
            "Operation",
            operation,
            NodeCapability::Engine("zone order after an earlier instruction of the program"),
        ));
    }
    let Walked {
        owner,
        revealed,
        admitted,
    } = walk(lowering, scope, operation)?;
    card_sets::show(scope, revealed);
    let one = matches!(count, ir::Expr::Constant(1));
    card_sets::walked(scope, owner, revealed, admitted, one, filter);
    Ok(())
}

/// What one walk read. It has shown nothing yet.
pub(super) struct Walked {
    pub owner: Register,
    /// The cards from the top through the last admitted one.
    pub revealed: Register,
    pub admitted: Register,
}

/// Read the cards of one walk. The caller has proved that the order of that
/// library is known here, and it shows the cards.
pub(super) fn walk(
    lowering: &mut Lowering,
    scope: &mut Scope,
    operation: &ir::Operation,
) -> Lowered<Walked> {
    let ir::Operation::RevealUntil {
        library,
        filter,
        count,
        at_most,
    } = operation
    else {
        unreachable!("dispatched library walk")
    };
    let owner = lowering.field("library", |lowering| {
        players::lower_player(lowering, scope, library)
    })?;
    let amount = lowering.field("count", |lowering| {
        values::nonnegative(lowering, scope, count)
    })?;
    let cap = at_most
        .as_ref()
        .map(|cap| {
            lowering.field("at_most", |lowering| {
                values::nonnegative(lowering, scope, cap)
            })
        })
        .transpose()?;
    let test = lowering.field("filter", |lowering| {
        card_choice::card_filter(lowering, scope, filter)
    })?;
    let held = objects::select_region(
        lowering,
        scope,
        objects::Region::Library(owner),
        test.clone(),
    )?;
    let region = movement::resolve_region(scope, RegionKind::Library, Some(owner));
    let mut revealed = select(
        scope,
        SelectorKind::TopObjectsThroughMatch,
        vec![region, held, amount],
    );
    if let Some(cap) = cap {
        revealed = select(
            scope,
            SelectorKind::TopObjectsOfSetInRegion,
            vec![revealed, region, cap],
        );
    }
    let admitted =
        objects::select_matching(lowering, scope, revealed, MAXIMUM_BOUNDED_ITEMS, test)?;
    Ok(Walked {
        owner,
        revealed,
        admitted,
    })
}

fn select(scope: &mut Scope, selector: SelectorKind, inputs: Vec<Register>) -> Register {
    scope.emitter.require(Capability::CandidateSelection);
    let out = scope.emitter.register(ValueType::ObjectSet);
    scope.emitter.push(Operation::Select {
        out,
        selector,
        inputs,
        maximum: MAXIMUM_BOUNDED_ITEMS,
    });
    out
}

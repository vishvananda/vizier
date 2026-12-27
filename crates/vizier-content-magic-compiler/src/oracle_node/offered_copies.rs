//! "Copy it. You may cast the copy." (rules 608.2g and 707.12).
//!
//! A copy of a card exists only for the cast that follows: it is made where
//! the card is, and it ceases to exist if nobody casts it (rule 704.5e). The
//! copy instruction therefore makes nothing itself. It names the cards, and
//! the offer that follows makes the copies, casts from them and ends the
//! others.
//!
//! Work: one visit of the next instruction and of each offered set.

#![forbid(clippy::wildcard_enum_match_arm)]

use oracle_ir_grammar::model::ir;
use vizier_rules::{MAXIMUM_CARD_COPIES, Register};

use super::bindings::Scope;
use super::context::{Lowered, Lowering, NodeCapability};
use super::play_cards;

/// The cards of a copy instruction, and the copies of each.
#[derive(Debug, Clone)]
pub(super) struct OfferedCopies {
    /// The result that names the copies.
    pub result: u32,
    pub cards: Register,
    pub times: u8,
    /// The player who makes the copies, and so the only one who casts them.
    pub maker: ir::PlayerRef,
    /// The copies are of "the exiled card", so the offer of "the copy" is one
    /// of each copy.
    pub each_exiled: bool,
}

/// Whether the instruction after the copy offers the copies to be cast: by
/// itself, as a "may", or as an optional payment.
pub(super) fn cast_next(rest: &[ir::Instruction], result: u32) -> bool {
    let [_, next, ..] = rest else {
        return false;
    };
    match next {
        ir::Instruction::Effect {
            operation: ir::Operation::PayCost { cost, .. },
            ..
        } => {
            let [ir::CostPart::PlayerAction { body, .. }] = cost.parts.as_slice() else {
                return false;
            };
            offer_of(body, result)
        }
        ir::Instruction::Effect { operation, .. } => casts(operation, result),
        ir::Instruction::Optional { body, .. } => offer_of(body, result),
        ir::Instruction::Group(..)
        | ir::Instruction::If { .. }
        | ir::Instruction::Repeatable(..)
        | ir::Instruction::ForEachPlayer { .. }
        | ir::Instruction::ChooseOne { .. }
        | ir::Instruction::RepeatableWithLimit { .. }
        | ir::Instruction::ForEachObject { .. }
        | ir::Instruction::ForEachPlayerInTurnOrder { .. }
        | ir::Instruction::ForEachPlayerInChosenOrder { .. } => false,
    }
}

fn offer_of(body: &ir::Program, result: u32) -> bool {
    matches!(
        body.instructions.as_slice(),
        [ir::Instruction::Effect { operation, .. }] if casts(operation, result)
    )
}

fn casts(operation: &ir::Operation, result: u32) -> bool {
    if let ir::Operation::PlayCards {
        action: ir::CardPlayAction::CastSpell,
        cards,
        ..
    } = operation
    {
        names(cards, result)
    } else {
        false
    }
}

/// Whether the set is the copies, or those of them that satisfy a filter.
/// "The copy" names the copies of the copy instruction before it, which is
/// the one that the caller holds.
pub(super) fn names(cards: &ir::ObjectSet, result: u32) -> bool {
    let mut cards = cards;
    while let ir::ObjectSet::Matching { objects, .. } = cards {
        cards = objects;
    }
    matches!(cards, ir::ObjectSet::Copies(copies) if copies.0 == result)
        || matches!(
            cards,
            ir::ObjectSet::Earlier {
                what: ir::EarlierObjects::CopiedSpell,
                by: None,
            }
        )
}

/// Name the cards that the next offer copies.
pub(super) fn record(
    lowering: &mut Lowering,
    scope: &mut Scope,
    operation: &ir::Operation,
    result: u32,
) -> Lowered<()> {
    let ir::Operation::CopyCards {
        actor,
        objects,
        times,
    } = operation
    else {
        return Err(lowering.refuse("Operation", operation, NodeCapability::Lowering));
    };
    let ir::PlayerSet::One(maker) = actor else {
        return Err(lowering.refuse(
            "PlayerSet",
            actor,
            NodeCapability::Engine("copies of cards that several players make"),
        ));
    };
    let times = if let ir::Expr::Constant(times) = times
        && let Ok(times) = u8::try_from(*times)
        && (1..=MAXIMUM_CARD_COPIES).contains(&times)
    {
        times
    } else {
        return Err(lowering.refuse(
            "Expr",
            times,
            NodeCapability::Engine("computed number of copies of a card"),
        ));
    };
    // "Copy the exiled card" copies each card when the record holds several
    // (rule 607.3).
    let each_exiled = matches!(
        objects,
        ir::ObjectSet::One(ir::ObjectRef::Query { objects, index: 0 })
            if super::exile_record::names(objects)
    );
    let cards = lowering.field("objects", |lowering| {
        play_cards::copied_cards(lowering, scope, maker, objects)
    })?;
    scope.offered_copies = Some(OfferedCopies {
        result,
        cards,
        times,
        maker: maker.clone(),
        each_exiled,
    });
    Ok(())
}

/// "You may copy it. If you do, you may cast the copy." A copy that nothing
/// casts ceases to exist, so the two choices are the one offer of the cast:
/// declining it cannot be told from declining the copy.
///
/// Work: one visit of the two instructions.
pub(super) fn optional_copy(
    lowering: &mut Lowering,
    scope: &mut Scope,
    rest: &[ir::Instruction],
) -> Option<Lowered<usize>> {
    let [
        ir::Instruction::Effect {
            result: receipt,
            operation:
                ir::Operation::PayCost {
                    player: ir::PlayerRef::AbilityController,
                    cost,
                    optional: true,
                },
        },
        ir::Instruction::If {
            condition: ir::Condition::PaymentChosen(chosen),
            then,
            otherwise,
        },
        ..,
    ] = rest
    else {
        return None;
    };
    let [
        ir::CostPart::PlayerAction {
            player: ir::PlayerRef::AbilityController,
            body,
        },
    ] = cost.parts.as_slice()
    else {
        return None;
    };
    let [ir::Instruction::Effect { result, operation }] = body.instructions.as_slice() else {
        return None;
    };
    if !matches!(operation, ir::Operation::CopyCards { .. })
        || chosen.0 != receipt.0
        || !otherwise.instructions.is_empty()
    {
        return None;
    }
    let offer = match then.instructions.as_slice() {
        [ir::Instruction::Effect { operation, .. }] if casts(operation, result.0) => operation,
        [ir::Instruction::Optional { body, .. }] => {
            let [ir::Instruction::Effect { operation, .. }] = body.instructions.as_slice() else {
                return None;
            };
            if !casts(operation, result.0) {
                return None;
            }
            operation
        }
        _ => return None,
    };
    Some(
        record(lowering, scope, operation, result.0)
            .and_then(|()| play_cards::lower(lowering, scope, offer, true))
            .map(|()| 2),
    )
}

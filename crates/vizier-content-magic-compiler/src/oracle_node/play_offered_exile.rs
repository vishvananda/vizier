//! A later permission names the cards of an exile whose arrivals no register
//! holds after it (rules 400.7 and 608.2c).
//!
//! "You may exile the top card of your library. ... You may play that card
//! this turn": the exile is in a branch. The arrivals go into a capture that
//! stays empty when the player declines.
//!
//! "Each opponent exiles cards from the top of their library until ... you may
//! cast cards exiled this way": each visit of the loop adds the cards of its
//! scan to one set, and they all move after the last visit (rule 608.2e).
//!
//! Work: one scan for each visit, and one move of the gathered set.
#![forbid(clippy::wildcard_enum_match_arm)]

use oracle_ir_grammar::model::ir;
use vizier_rules::{CaptureKind, CaptureSpec, Operation, RegionKind, Register, ValueType};

use super::bindings::Scope;
use super::{movement, receipt};

const OFFERED_ARRIVALS: CaptureSpec = CaptureSpec {
    tag: vizier_rules::OFFERED_ARRIVALS_CAPTURE,
    kind: CaptureKind::ChosenValue,
    value_type: ValueType::ObjectSet,
};

/// The instruction of the exile, and where its cards are.
#[derive(Debug, Clone, Copy)]
pub(super) struct OfferedExile {
    result: u32,
    cards: Cards,
}

#[derive(Debug, Clone, Copy)]
enum Cards {
    /// The exile is not lowered.
    Unlowered,
    /// Moved in a branch: the arrivals are in the capture.
    Arrived,
    /// The set capture of the library cards of the visits, which the
    /// permission moves.
    Gathered(u16),
}

/// Note an exile whose cards a later instruction permits. A program has room
/// for one.
pub(super) fn note(scope: &mut Scope, rest: &[ir::Instruction]) {
    if scope.offered_exile.is_some() {
        return;
    }
    let result = match rest {
        [
            ir::Instruction::Optional {
                decider: ir::PlayerRef::AbilityController,
                body,
            },
            later @ ..,
        ] => offered_top(body).filter(|result| super::play_grant::permits_later(*result, later)),
        // The permission is the next instruction: it makes the move.
        [ir::Instruction::ForEachPlayer { body, .. }, next, ..] => scan(body)
            .filter(|result| super::play_grant::permits_later(*result, std::slice::from_ref(next))),
        [] | [_, ..] => None,
    };
    scope.offered_exile = result
        .filter(|result| *result != u32::MAX)
        .map(|result| OfferedExile {
            result,
            cards: Cards::Unlowered,
        });
}

/// The result of a sole face-up exile of the top cards of a library.
fn offered_top(body: &ir::Program) -> Option<u32> {
    if let [
        ir::Instruction::Effect {
            result,
            operation:
                ir::Operation::Move {
                    objects: ir::ObjectSet::Take { .. },
                    destination:
                        ir::MovementDestination::Exile {
                            visibility: ir::ExileVisibility::FaceUp,
                            ..
                        },
                    ..
                },
        },
    ] = body.instructions.as_slice()
    {
        Some(result.0)
    } else {
        None
    }
}

/// The result of a sole scan that exiles until a total of the cards.
fn scan(body: &ir::Program) -> Option<u32> {
    if let [
        ir::Instruction::Effect {
            result,
            operation:
                ir::Operation::ExileLibraryUntil {
                    stop: ir::ExileLibraryStop::CumulativeAtLeast { .. },
                    ..
                },
        },
    ] = body.instructions.as_slice()
    {
        Some(result.0)
    } else {
        None
    }
}

/// The noted exile, when this instruction is it.
fn here(scope: &Scope) -> Option<OfferedExile> {
    scope.offered_exile.filter(|noted| {
        matches!(noted.cards, Cards::Unlowered) && scope.result == Some(noted.result)
    })
}

/// Add the cards that one visit of the noted loop scanned to its set, in
/// place of their move. `false` is another scan.
pub(super) fn gather(scope: &mut Scope, scanned: Register) -> bool {
    let Some(noted) = here(scope) else {
        return false;
    };
    let Some(tag) = receipt::gathered_set(
        scope,
        vizier_rules::GATHERED_OBJECTS_CAPTURE,
        ValueType::ObjectSet,
    ) else {
        return false;
    };
    scope.emitter.push(Operation::Capture {
        capture_tag: tag,
        value: scanned,
    });
    scope.offered_exile = Some(OfferedExile {
        cards: Cards::Gathered(tag),
        ..noted
    });
    true
}

/// Move the cards of the noted exile and keep their arrivals. `false` is
/// another move.
pub(super) fn move_cards(
    scope: &mut Scope,
    cards: Register,
    exile: Register,
    owner: Register,
) -> bool {
    let Some(noted) = here(scope) else {
        return false;
    };
    let Some((moves, arrivals)) = scope.emitter.move_arrivals(cards, exile, owner, None) else {
        return false;
    };
    for operation in moves {
        scope.emitter.push(operation);
    }
    scope.emitter.capture(OFFERED_ARRIVALS);
    scope.emitter.push(Operation::Capture {
        capture_tag: OFFERED_ARRIVALS.tag,
        value: arrivals,
    });
    scope.offered_exile = Some(OfferedExile {
        cards: Cards::Arrived,
        ..noted
    });
    true
}

/// Whether the exile of this instruction kept its cards.
pub(super) fn kept(scope: &Scope, result: u32) -> bool {
    scope
        .offered_exile
        .is_some_and(|noted| !matches!(noted.cards, Cards::Unlowered) && noted.result == result)
}

/// The arrivals of the kept cards, which are none when the player declined.
/// A gathered set moves here, after the last visit of its loop, with the
/// controller of the ability as the player of the event.
pub(super) fn arrivals(scope: &mut Scope, controller: Register) -> Option<Register> {
    let noted = scope.offered_exile?;
    match noted.cards {
        Cards::Unlowered => None,
        Cards::Arrived => Some(receipt::load(
            scope,
            OFFERED_ARRIVALS.tag,
            ValueType::ObjectSet,
        )),
        Cards::Gathered(tag) => {
            let cards = receipt::load(scope, tag, ValueType::ObjectSet);
            let exile = movement::resolve_region(scope, RegionKind::Exile, None);
            let (moves, arrivals) = scope
                .emitter
                .move_arrivals(cards, exile, controller, None)?;
            for operation in moves {
                scope.emitter.push(operation);
            }
            super::card_sets::left_by_top_move(scope);
            // No later instruction may take the program off the cursor.
            scope.counts_after_change = true;
            Some(arrivals)
        }
    }
}

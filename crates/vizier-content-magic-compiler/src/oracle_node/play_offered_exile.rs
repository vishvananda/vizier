//! "You may exile the top card of your library. ... You may play that card
//! this turn": the exile is in a branch, whose registers no later instruction
//! reads. The arrivals go into a capture that stays empty when the player
//! declines, and the permission reads it (rules 400.7 and 608.2c).
#![forbid(clippy::wildcard_enum_match_arm)]

use oracle_ir_grammar::model::ir;
use vizier_rules::{CaptureKind, CaptureSpec, Operation, Register, ValueType};

use super::bindings::Scope;

/// One of the capture tags of the sets that zone changes moved, which is
/// empty until a move writes it.
const OFFERED_ARRIVALS: CaptureSpec = CaptureSpec {
    tag: 65_421,
    kind: CaptureKind::ChosenValue,
    value_type: ValueType::ObjectSet,
};

/// The instruction of the exile, and whether its move was lowered.
#[derive(Debug, Clone, Copy)]
pub(super) struct OfferedExile {
    result: u32,
    moved: bool,
}

/// Note an offered exile of the top cards of the player's library whose cards
/// a later instruction permits. A program has room for one.
pub(super) fn note(scope: &mut Scope, rest: &[ir::Instruction]) {
    let [ir::Instruction::Optional { decider, body }, later @ ..] = rest else {
        return;
    };
    if !matches!(decider, ir::PlayerRef::AbilityController) || scope.offered_exile.is_some() {
        return;
    }
    let [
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
    else {
        return;
    };
    if result.0 != u32::MAX && super::play_grant::permits_later(result.0, later) {
        scope.offered_exile = Some(OfferedExile {
            result: result.0,
            moved: false,
        });
    }
}

/// Move the cards of the noted exile and keep their arrivals. `false` is
/// another move.
pub(super) fn move_cards(
    scope: &mut Scope,
    cards: Register,
    exile: Register,
    owner: Register,
) -> bool {
    let Some(noted) = scope
        .offered_exile
        .filter(|noted| !noted.moved && scope.result == Some(noted.result))
    else {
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
        moved: true,
        ..noted
    });
    true
}

/// Whether the exile of this instruction kept its arrivals.
pub(super) fn kept(scope: &Scope, result: u32) -> bool {
    scope
        .offered_exile
        .is_some_and(|noted| noted.moved && noted.result == result)
}

/// The kept arrivals, which are none when the player declined.
pub(super) fn arrivals(scope: &mut Scope) -> Register {
    let out = scope.emitter.register(ValueType::ObjectSet);
    scope.emitter.push(Operation::LoadCapture {
        out,
        capture_tag: OFFERED_ARRIVALS.tag,
    });
    out
}

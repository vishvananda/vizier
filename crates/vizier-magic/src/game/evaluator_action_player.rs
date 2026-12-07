//! Route typed actions that change player state to their canonical owner.
#[path = "evaluator_action_learn.rs"]
mod learn;
#[path = "evaluator_action_life_drain.rs"]
pub(crate) mod life_drain;
#[path = "evaluator_action_waterbend.rs"]
mod waterbend;
use super::{ActionKind, EvaluationError, ProgramEffect, Register, RegisterFile};

pub(super) fn evaluate(
    kind: ActionKind,
    inputs: &[Register],
    registers: &RegisterFile,
    effects: &mut Vec<ProgramEffect>,
) -> Option<Result<(), EvaluationError>> {
    match kind {
        ActionKind::TakeExclusiveDesignation => Some(crate::game::initiative::evaluate_action(
            inputs, registers, effects,
        )),
        ActionKind::LearnLesson => Some(learn::evaluate(inputs, registers, effects)),
        ActionKind::DrainOpponentLife => Some(life_drain::evaluate(inputs, registers, effects)),
        ActionKind::WaterbendOrDiscard => Some(waterbend::evaluate(inputs, registers, effects)),
        ActionKind::BecomeMonarch => Some(crate::game::monarch::evaluate_action(
            inputs, registers, effects,
        )),
        ActionKind::Ascend => Some(crate::game::ascend::evaluate_action(
            inputs, registers, effects,
        )),
        ActionKind::IncreaseSpeed => Some(crate::game::speed::evaluate_action(
            inputs, registers, effects,
        )),
        ActionKind::DiscardHand | ActionKind::DiscardHands => Some(super::evaluate_discard_hand(
            kind, inputs, registers, effects,
        )),
        _ => None,
    }
}

//! Commit coin flips before the next instruction reads them (rules 705 and
//! 608.2c). Each coin is one public random outcome that replay checks. The
//! capture is the number of heads. A flip that a player calls records the call
//! as heads, so the capture is also the number of flips that the player won.
//! That record is what "whenever you win a coin flip" reads.
//!
//! Work: one draw from the match's random source for each coin. Flips until a
//! loss stop at the item bound, which no run of fair coins reaches.
#![forbid(clippy::wildcard_enum_match_arm)]

use vizier_core::{ObjectId, PlayerId};

use super::{Step, resolution_prefix, stage_prepared};
use crate::game::{EngineFault, MagicEngine, random_outcome};
use crate::state::{
    CalledCoinFlipEvent, CauseRef, EvaluationValue, MagicEventKind, ProgramEvaluation,
};

pub(super) fn step(
    view: &MagicEngine,
    object: ObjectId,
    evaluation: &mut ProgramEvaluation,
    cause: CauseRef,
    (count, caller, until_loss): (u16, Option<PlayerId>, bool),
) -> Result<Step, EngineFault> {
    let mut plan = resolution_prefix(view, object);
    let mut rng = view.state.rng;
    let mut heads = 0_i64;
    for flip in 0..count {
        let (head, after, outcome) = random_outcome::binary(view, rng)?;
        rng = after;
        heads += i64::from(head);
        plan.before.push(match (caller, outcome) {
            (Some(player), MagicEventKind::RandomOutcome(random)) => {
                MagicEventKind::CalledCoinFlip(CalledCoinFlipEvent {
                    random,
                    player,
                    call_heads: true,
                    ordinal: u64::from(flip) + 1,
                })
            }
            (_, outcome) => outcome,
        });
        if until_loss && !head {
            break;
        }
    }
    let (state, initial, events) = stage_prepared(view, object, cause, plan)?;
    let continuation = &mut evaluation.continuation.state;
    continuation
        .invalid_captures
        .remove(&vizier_rules::DIE_RESULT_CAPTURE);
    continuation.captures.insert(
        vizier_rules::DIE_RESULT_CAPTURE,
        EvaluationValue::Int(heads),
    );
    Ok(Step {
        state,
        initial,
        events,
        decision: None,
        pending: None,
        complete: false,
        work_required: None,
    })
}

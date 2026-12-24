//! Commit coin flips before the next instruction reads them (rules 705 and
//! 608.2c). Each coin is one public random outcome that replay checks. The
//! capture is the number of heads of uncalled flips, and the number of flips
//! won of called flips. A called flip records its call, which is what
//! "whenever you win a coin flip" reads.
//!
//! Work: one draw from the match's random source for each coin.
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
    (count, caller, calls): (u16, Option<PlayerId>, &[bool]),
) -> Result<Step, EngineFault> {
    let mut plan = resolution_prefix(view, object);
    let mut rng = view.state.rng;
    let mut counted = 0_i64;
    for flip in 0..count {
        let (head, after, outcome) = random_outcome::binary(view, rng)?;
        rng = after;
        let (event, counts) = match (caller, outcome) {
            (Some(player), MagicEventKind::RandomOutcome(random)) => {
                let call_heads = *calls
                    .get(usize::from(flip))
                    .ok_or(EngineFault::InvalidResolutionEffect)?;
                let flip = CalledCoinFlipEvent {
                    random: *random,
                    player,
                    call_heads,
                    ordinal: u64::from(flip) + 1,
                };
                (
                    MagicEventKind::CalledCoinFlip(Box::new(flip)),
                    head == call_heads,
                )
            }
            (_, outcome) => (outcome, head),
        };
        counted += i64::from(counts);
        plan.before.push(event);
    }
    let (state, initial, events) = stage_prepared(view, object, cause, plan)?;
    let continuation = &mut evaluation.continuation.state;
    continuation
        .invalid_captures
        .remove(&vizier_rules::DIE_RESULT_CAPTURE);
    continuation.captures.insert(
        vizier_rules::DIE_RESULT_CAPTURE,
        EvaluationValue::Int(counted),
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

//! Rebuild a reveal from the typed draw and the recipient's recorded draw fact.
use crate::game::{EngineFault, MagicEngine};
use crate::state::{EvaluationRequest, ProgramEvaluation};
use vizier_core::{ObjectId, PlayerId};

pub(in crate::game) fn rebuild(
    engine: &MagicEngine,
    object: ObjectId,
    chooser: PlayerId,
) -> Result<ProgramEvaluation, EngineFault> {
    let card = crate::game::turn_history::last_drawn_this_turn(engine.rules_query(), chooser)
        .ok_or(EngineFault::InvalidInFlightCursor)?;
    if let Some(rebuilt) = crate::game::resolution_evaluation::rebuild_hand_shuffle_miracle(
        engine, object, chooser, card,
    ) {
        return rebuilt;
    }
    let mut evaluation =
        crate::game::resolution_evaluation::rebuild_draw_prefix(engine, object, chooser)?;
    let Some(EvaluationRequest::Draw(draw)) = evaluation.requests.pop_front() else {
        return Err(EngineFault::InvalidInFlightCursor);
    };
    if draw.player != chooser || draw.count <= 0 {
        return Err(EngineFault::InvalidInFlightCursor);
    }
    evaluation
        .requests
        .push_front(EvaluationRequest::MiracleReveal {
            card,
            remainder: (draw.count > 1).then_some(crate::state::DrawInstruction {
                count: draw.count - 1,
                ..draw
            }),
        });
    crate::game::resolution_evaluation::draw_cast::restore_drawn(engine, &mut evaluation, chooser)?;
    Ok(evaluation)
}

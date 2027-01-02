//! Rebuild a wait that comes before an instruction.
//!
//! A player answers where a discarded card goes before the instruction that
//! discards it (rules 614.1 and 701.9a). The owner of a commander answers
//! before the instruction that would put it into a hand or a library (rule
//! 903.9b). The cursor then stands at that instruction, and not after it as
//! for a choice of the program.
#![forbid(clippy::wildcard_enum_match_arm)]

use crate::game::evaluator::sequence::Stop;
use crate::game::resolution_evaluation::{context::Context, modal_prefix, performed_totals};
use vizier_core::ObjectId;
use vizier_rules::choice_prefix::{ChoicePosition, acting_positions, acts_first, staged_act};

use super::{ResolutionRecord, equivalent_at, place, position_at, record, recorded, seek};
use crate::game::{EngineFault, MagicEngine};
use crate::state::{EvaluationCursor, ProgramEvaluation};

/// The instruction that the cursor does next.
fn reached(cursor: &EvaluationCursor) -> Option<ChoicePosition> {
    let (_, next) = place(cursor);
    position_at(cursor, Some(next))
}

/// What a rebuild cannot evaluate again. A wait before the first change needs
/// no record, because a new evaluation reaches it.
pub(in crate::game::resolution_evaluation) fn progress(
    engine: &MagicEngine,
    evaluation: &ProgramEvaluation,
) -> Option<ResolutionRecord> {
    let (program, _) = engine.pack.verified_program(evaluation.program)?;
    let position = reached(&evaluation.continuation.cursor)?;
    if acts_first(program, &position) {
        return None;
    }
    let wait = acting_positions(program)?
        .iter()
        .position(|candidate| *candidate == position)?;
    let staged = staged_act(program, &position)?;
    record(engine, evaluation, wait, &position, staged)
}

/// Move an evaluation to directly before the instruction of its next effect.
/// The reads before it change nothing, so it is the same resolution.
///
/// Work: each instruction up to the effect runs once. The evaluation is
/// copied before each instruction outside a group.
pub(in crate::game::resolution_evaluation) fn before_effect(
    engine: &MagicEngine,
    context: &Context<'_>,
    object: ObjectId,
    mut evaluation: ProgramEvaluation,
) -> Result<ProgramEvaluation, EngineFault> {
    let query = engine.rules_query();
    let mut reached = None;
    loop {
        // Without work the cursor only leaves the blocks that are done.
        let chunk = context.resume(query, object, &mut evaluation, 0)?;
        let Stop::Work { required } = chunk.stop else {
            return reached.ok_or(EngineFault::ProgramEvaluation);
        };
        let grouped = evaluation
            .continuation
            .cursor
            .frames
            .iter()
            .any(|frame| frame.group.is_some());
        if !grouped {
            reached = Some(evaluation.clone());
        }
        let chunk = context.resume(query, object, &mut evaluation, required)?;
        if !chunk.effects.is_empty() {
            return reached.ok_or(EngineFault::ProgramEvaluation);
        }
        if chunk.complete || chunk.fizzled {
            return Err(EngineFault::ProgramEvaluation);
        }
    }
}

/// The evaluation that waits before an instruction of `object`: from the
/// record of the wait, or from the start if nothing changed before it.
pub(in crate::game) fn rebuild(
    engine: &MagicEngine,
    object: ObjectId,
    mode: Option<u32>,
) -> Result<ProgramEvaluation, EngineFault> {
    if !engine.rules_query().is_resolving_object(object) {
        return Err(EngineFault::InvalidInFlightCursor);
    }
    let evaluation = modal_prefix::rebuild(engine, object, mode)?;
    let record = recorded(engine, &evaluation);
    reach(engine, object, evaluation, record)
}

/// The evaluation that goes on in a game that changed while the question
/// waited. The reads before the instruction run again, and the record gives
/// the other values. Without a record the resolution had changed nothing.
pub(in crate::game) fn again(
    engine: &MagicEngine,
    object: ObjectId,
    mode: Option<u32>,
    record: Option<ResolutionRecord>,
) -> Result<ProgramEvaluation, EngineFault> {
    let evaluation = modal_prefix::rebuild(engine, object, mode)?;
    match record {
        Some(_) => reach(engine, object, evaluation, record),
        None => Ok(evaluation),
    }
}

fn reach(
    engine: &MagicEngine,
    object: ObjectId,
    mut evaluation: ProgramEvaluation,
    record: Option<ResolutionRecord>,
) -> Result<ProgramEvaluation, EngineFault> {
    let context = Context::load(engine.rules_query(), object)?;
    if let Some(record) = record {
        let (program, _) = engine
            .pack
            .verified_program(evaluation.program)
            .ok_or(EngineFault::AbilityProgram)?;
        let position = usize::try_from(record.wait)
            .ok()
            .and_then(|wait| acting_positions(program)?.into_iter().nth(wait))
            .ok_or(EngineFault::InvalidInFlightCursor)?;
        let staged = staged_act(program, &position).ok_or(EngineFault::InvalidInFlightCursor)?;
        seek(
            engine,
            &context,
            object,
            &mut evaluation,
            (&position, staged),
            Some(record),
        )?;
    } else {
        evaluation = before_effect(engine, &context, object, evaluation)?;
    }
    // The step that asks has only marked the object as resolving, and it
    // records each total that the program reads as zero.
    performed_totals::observe(engine, &mut evaluation, None, &[])?;
    Ok(evaluation)
}

/// Whether both evaluations wait before one instruction with the same values.
pub(in crate::game) fn same_pending(
    engine: &MagicEngine,
    rebuilt: &ProgramEvaluation,
    waiting: &ProgramEvaluation,
) -> bool {
    rebuilt == waiting
        || reached(&rebuilt.continuation.cursor).is_some_and(|position| {
            engine
                .pack
                .verified_program(rebuilt.program)
                .and_then(|(program, _)| Some((program, staged_act(program, &position)?)))
                .is_some_and(|(program, staged)| {
                    equivalent_at(engine, rebuilt, waiting, (program, &position, &staged))
                })
        })
}

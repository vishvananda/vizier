//! The terminal encode instruction has no live prefix operands to replay.
use super::{Prefix, Step, context, resolution_prefix, run, stage_prepared};
use crate::game::in_flight::{InFlightAction, InFlightStage};
use crate::game::{EngineFault, MagicCommandMeta, MagicEngine, MagicOutcome};
use crate::state::{CauseRef, ObjectRole, ProgramEvaluation};
use vizier_core::ObjectId;

pub(in crate::game) fn rebuild(
    engine: &MagicEngine,
    object: ObjectId,
) -> Result<ProgramEvaluation, EngineFault> {
    if !engine.rules_query().is_resolving_object(object) {
        return Err(EngineFault::InvalidInFlightCursor);
    }
    let context = context::Context::load(engine.rules_query(), object)?;
    let (program, _) = engine
        .pack
        .verified_program(context.program())
        .ok_or(EngineFault::AbilityProgram)?;
    vizier_content_magic::cipher_program::decode_encoding_prefix(program)
        .ok_or(EngineFault::InvalidInFlightCursor)?;
    let mut evaluation = context.new_evaluation(engine.rules_query())?;
    evaluation.continuation.registers.values.fill(None);
    evaluation.continuation.state.validated_targets.clear();
    evaluation.continuation.state.invalid_registers.clear();
    evaluation.continuation.state.captures.clear();
    evaluation.continuation.state.invalid_captures.clear();
    evaluation.continuation.cursor.root_next =
        u32::try_from(program.operations.len() - 1).map_err(|_| EngineFault::AbilityProgram)?;
    evaluation.continuation.state.remaining_work = crate::game::evaluator::operation_work(
        engine.pack.ruleset(),
        program
            .operations
            .last()
            .ok_or(EngineFault::AbilityProgram)?,
    )
    .map_err(|_| EngineFault::ProgramEvaluation)?;
    Ok(evaluation)
}

/// Whether `evaluation` waits at the encoding. A prefix that moved fewer
/// objects than its bound, such as a replaced mill, leaves more work than the
/// last instruction needs.
fn expected(
    engine: &MagicEngine,
    object: ObjectId,
    evaluation: &ProgramEvaluation,
) -> Result<bool, EngineFault> {
    let mut expected = rebuild(engine, object)?;
    let left = evaluation.continuation.state.remaining_work;
    if left >= expected.continuation.state.remaining_work {
        expected.continuation.state.remaining_work = left;
    }
    Ok(expected == *evaluation)
}

pub(in crate::game) fn pending(engine: &MagicEngine, object: ObjectId) -> bool {
    engine.in_flight.as_ref().is_some_and(|cursor| {
        cursor.subject.object_opt() == Some(object)
            && cursor
                .evaluation
                .as_ref()
                .is_some_and(|evaluation| expected(engine, object, evaluation) == Ok(true))
    })
}

pub(in crate::game) fn candidates(engine: &MagicEngine, object: ObjectId) -> Option<Vec<ObjectId>> {
    pending(engine, object)
        .then(|| crate::game::cipher::candidates(engine.rules_query(), object).ok())
        .flatten()
}

pub(in crate::game) fn validate(
    engine: &MagicEngine,
    cursor: &InFlightAction,
) -> Result<(), EngineFault> {
    let object = cursor.subject.object();
    let waits = match &cursor.evaluation {
        Some(evaluation) => expected(engine, object, evaluation)?,
        None => false,
    };
    let Some(ObjectRole::Spell(spell)) = engine.state.active_object(object).map(|row| &row.role)
    else {
        return Err(EngineFault::InvalidInFlightCursor);
    };
    let InFlightStage::ObjectChoice { candidates, chosen } = &cursor.stage else {
        return Err(EngineFault::InvalidInFlightChoices);
    };
    if !waits
        || !chosen.is_empty()
        || cursor.decision_player != spell.controller
        || *candidates != crate::game::cipher::candidates(engine.rules_query(), object)?
    {
        return Err(EngineFault::InvalidInFlightChoices);
    }
    Ok(())
}

pub(super) fn step(
    view: &MagicEngine,
    object: ObjectId,
    evaluation: &mut ProgramEvaluation,
    cause: CauseRef,
) -> Result<Step, EngineFault> {
    let context = context::Context::load(view.rules_query(), object)?;
    // The wait holds no operand. A branch before it can have made the
    // register file longer than that of a rebuild, so take the latter's.
    evaluation.continuation.registers = context
        .new_evaluation(view.rules_query())?
        .continuation
        .registers;
    evaluation.continuation.registers.values.fill(None);
    evaluation.continuation.state.validated_targets.clear();
    evaluation.continuation.state.invalid_registers.clear();
    evaluation.continuation.state.captures.clear();
    evaluation.continuation.state.invalid_captures.clear();
    let candidates = crate::game::cipher::candidates(view.rules_query(), object)?;
    let decision = (!candidates.is_empty()).then_some((
        context.controller(),
        InFlightStage::ObjectChoice {
            candidates,
            chosen: Vec::new(),
        },
    ));
    let (state, initial, events) =
        stage_prepared(view, object, cause, resolution_prefix(view, object))?;
    Ok(Step {
        state,
        initial,
        events,
        decision,
        pending: None,
        complete: false,
        work_required: None,
    })
}

pub(in crate::game) fn finish(
    engine: &mut MagicEngine,
    meta: MagicCommandMeta,
    object: ObjectId,
    chosen: Option<ObjectId>,
    cursor: &InFlightAction,
) -> MagicOutcome {
    if let Err(error) = validate(engine, cursor) {
        return crate::game::command::faulted(error);
    }
    let plan = match chosen
        .map(|bearer| crate::game::cipher::encode(engine, object, bearer))
        .transpose()
    {
        Ok(plan) => plan.unwrap_or_default(),
        Err(error) => return crate::game::command::faulted(error),
    };
    let Some(evaluation) = cursor.evaluation.clone() else {
        return crate::game::command::faulted(EngineFault::InvalidInFlightCursor);
    };
    run(
        engine,
        meta,
        object,
        evaluation,
        Some(Prefix::FinishRequest(plan)),
    )
}

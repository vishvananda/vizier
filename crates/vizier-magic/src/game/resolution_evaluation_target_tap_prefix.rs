//! Rebuild an output-free finite target tap loop without staging mutations.
#![forbid(clippy::wildcard_enum_match_arm)]
use crate::game::evaluator::EvaluationContinuationExt as _;
use crate::game::{EngineFault, MagicEngine};
use crate::state::ProgramEvaluation;
use vizier_core::ObjectId;
use vizier_rules::{ActionKind, IterationAuthority, Operation, ValueType};

pub(super) fn committed(operation: &Operation) -> bool {
    let Operation::ForEach {
        collection,
        item,
        maximum,
        authority: IterationAuthority::FiniteCollection,
        operations,
    } = operation
    else {
        return false;
    };
    let [
        Operation::ApplyAction {
            kind: ActionKind::SetObjectTapped,
            inputs,
            continuation_slot: None,
            item_bound: 1,
        },
    ] = operations.as_slice()
    else {
        return false;
    };
    collection.value_type == ValueType::TargetSet
        && item.value_type == ValueType::Target
        && *maximum > 0
        && *maximum <= vizier_rules::MAXIMUM_BOUNDED_ITEMS
        && matches!(inputs.as_slice(), [target, tapped] if target == item && tapped.value_type == ValueType::Bool)
}

pub(super) fn resume(
    engine: &MagicEngine,
    context: &super::context::Context<'_>,
    object: ObjectId,
    evaluation: &mut ProgramEvaluation,
    available: &mut u64,
) -> Result<(), EngineFault> {
    let (program, _) = engine
        .pack
        .verified_program(evaluation.program)
        .ok_or(EngineFault::AbilityProgram)?;
    let before = evaluation.continuation.cursor.clone();
    if !before.frames.is_empty()
        || !program
            .operations
            .get(before.root_next as usize)
            .is_some_and(committed)
    {
        return Err(EngineFault::InvalidInFlightCursor);
    }
    // Each collection member executes just the verified tap instruction. The
    // interpreter also charges loop entry/exit; retain all of that work.
    for _ in 0..(2 * usize::from(vizier_rules::MAXIMUM_BOUNDED_ITEMS) + 4) {
        // Normalize an exhausted iteration with zero work. This uses the
        // production cursor to clear its item register or enter the next
        // member, and cannot execute the following scalar instruction.
        let normalized = context.resume(engine.rules_query(), object, evaluation, 0)?;
        if normalized.complete || normalized.fizzled || !normalized.effects.is_empty() {
            return Err(EngineFault::InvalidInFlightCursor);
        }
        if evaluation.continuation.cursor.frames.is_empty()
            && evaluation.continuation.cursor.root_next == before.root_next + 1
        {
            return Ok(());
        }
        let prior = evaluation.continuation.cursor.clone();
        let work = evaluation
            .continuation
            .next_operation_work(engine.pack.ruleset(), program)
            .map_err(|_| EngineFault::ProgramEvaluation)?;
        if work == 0 {
            return Err(EngineFault::ProgramEvaluation);
        }
        *available = available
            .checked_sub(work)
            .ok_or(EngineFault::ProgramEvaluation)?;
        let chunk = context.resume(engine.rules_query(), object, evaluation, work)?;
        if chunk.complete
            || chunk.fizzled
            || evaluation.continuation.cursor == prior
            || super::request::evaluated_requests(&chunk.effects, context.controller()).is_some()
        {
            return Err(EngineFault::InvalidInFlightCursor);
        }
        if evaluation.continuation.cursor.frames.is_empty() {
            if evaluation.continuation.cursor.root_next != before.root_next + 1 {
                return Err(EngineFault::InvalidInFlightCursor);
            }
            return Ok(());
        }
    }
    Err(EngineFault::InvalidInFlightCursor)
}

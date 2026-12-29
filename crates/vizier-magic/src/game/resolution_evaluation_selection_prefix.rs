//! Rebuild an initial object selection from its typed operands and retained state.
//! Rebuild committed public choices without reapplying earlier effects.
#![forbid(clippy::wildcard_enum_match_arm)]
use crate::game::evaluator::EvaluationContinuationExt as _;
use crate::game::{EngineFault, MagicEngine};
use crate::state::ProgramEvaluation;
use vizier_core::{ObjectId, PlayerId};
use vizier_rules::{ActionKind, Operation};

#[path = "resolution_evaluation_optional_hand_prefix.rs"]
mod optional_hand;

pub(in crate::game) fn rebuild(
    engine: &MagicEngine,
    object: ObjectId,
    chooser: PlayerId,
) -> Result<ProgramEvaluation, EngineFault> {
    rebuild_for(engine, object, Some(chooser), None)
}

/// `rebuild` for an offer that names its mode.
pub(in crate::game) fn rebuild_in_mode(
    engine: &MagicEngine,
    object: ObjectId,
    chooser: PlayerId,
    mode_position: Option<u32>,
) -> Result<ProgramEvaluation, EngineFault> {
    rebuild_for(engine, object, Some(chooser), mode_position)
}

/// The selection, and a check of its chooser if the caller knows the player.
pub(super) fn rebuild_for(
    engine: &MagicEngine,
    object: ObjectId,
    chooser: Option<PlayerId>,
    mode_position: Option<u32>,
) -> Result<ProgramEvaluation, EngineFault> {
    if mode_position.is_none()
        && let Some(chooser) = chooser
        && let Some(evaluation) = optional_hand::try_rebuild(engine, object, chooser)
    {
        return Ok(evaluation);
    }
    if let Some(result) = super::attached_choice_prefix::try_rebuild(engine, object, chooser) {
        return result;
    }
    let context = super::context::Context::load(engine.rules_query(), object)?;
    let selects = |operation: &Operation| selects_objects(operation);
    let position =
        super::modal_prefix::position(engine, &context, object, mode_position, &selects)?;
    let mut evaluation = super::modal_prefix::rebuild(engine, object, position)?;
    let (program, _) = engine
        .pack
        .verified_program(evaluation.program)
        .ok_or(EngineFault::AbilityProgram)?;
    let committed_pump = super::optional_equipment::has_committed_pump(engine, object, program)?;
    // Below, only a committed pump repeats. The state has each other effect.
    super::staged_prefix::start_past(
        engine,
        &context,
        object,
        &mut evaluation,
        &selects,
        &|operation| {
            super::read_only_operation(operation)
                || committed_pump && super::committed_prefix_operation(operation)
        },
    )?;
    let mut available = evaluation.continuation.state.remaining_work;
    for _ in 0..128 {
        let operation = evaluation
            .continuation
            .next_instruction(program)
            .map_err(|_| EngineFault::InvalidInFlightCursor)?;
        let selection = selects(operation);
        let committed = committed_pump && super::committed_prefix_operation(operation);
        if !selection
            && !committed
            && !super::read_only_operation(operation)
            && !matches!(operation, Operation::If { .. })
        {
            return Err(EngineFault::InvalidInFlightCursor);
        }
        let work = evaluation
            .continuation
            .next_operation_work(engine.pack.ruleset(), program)
            .map_err(|_| EngineFault::ProgramEvaluation)?;
        available = available
            .checked_sub(work)
            .ok_or(EngineFault::ProgramEvaluation)?;
        // A loop stops at its first selection, which costs more than the loop.
        let budget = if selection && matches!(operation, Operation::ForEach { .. }) {
            available + work
        } else {
            work
        };
        let chunk = context.resume(engine.rules_query(), object, &mut evaluation, budget)?;
        if chunk.fizzled || chunk.complete {
            return Err(EngineFault::InvalidInFlightCursor);
        }
        if selection {
            let request = super::object_selection::evaluated_request(&chunk.effects)
                .ok_or(EngineFault::InvalidInFlightCursor)?;
            evaluation.requests.push_back(request);
            let player = super::object_selection::current(evaluation.requests.front())?.player;
            if chooser.is_some_and(|chooser| chooser != player) {
                return Err(EngineFault::InvalidInFlightChoices);
            }
            super::request::validate(engine, &evaluation)?;
            return Ok(evaluation);
        }
        if committed_pump && let Operation::ValidateTarget { target, .. } = operation {
            // The exact existing effect already witnesses successful validation
            // before the pump could change the target's characteristics.
            evaluation
                .continuation
                .state
                .invalid_registers
                .remove(&target.index);
        }
        if !committed && !chunk.effects.is_empty() {
            return Err(EngineFault::InvalidInFlightCursor);
        }
    }
    Err(EngineFault::InvalidInFlightCursor)
}

/// A choice of objects, or a loop that makes one for each of its items.
fn selects_objects(operation: &Operation) -> bool {
    if let Operation::ForEach { operations, .. } = operation {
        return operations.iter().any(selects_objects);
    }
    matches!(
        operation,
        Operation::ApplyAction {
            kind: ActionKind::ObjectSelection,
            ..
        }
    )
}

/// Turn-boundary decisions have no stack object and use their own root owner.
pub(in crate::game) fn matches_retained(
    engine: &MagicEngine,
    cursor: &crate::game::in_flight::InFlightAction,
) -> bool {
    let Some(object) = cursor.subject.object_opt() else {
        return false;
    };
    cursor.evaluation.as_ref().is_some_and(|retained| {
        rebuild(engine, object, cursor.decision_player)
            .is_ok_and(|rebuilt| super::same_pending(engine, &rebuilt, retained))
    })
}

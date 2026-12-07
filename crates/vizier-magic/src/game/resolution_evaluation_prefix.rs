//! Rebuild a scalar suspension without applying its already committed effects.
#![forbid(clippy::wildcard_enum_match_arm)]

use crate::SemanticScalarQueryObservation;
use crate::game::{EngineFault, MagicEngine};
use crate::state::{DecisionValue, EvaluationRequest, ProgramEvaluation};
use vizier_core::{ObjectId, PlayerId};
use vizier_rules::{ActionKind, Operation, ProposalKind};

pub(in crate::game) fn read_only_operation(operation: &Operation) -> bool {
    match operation {
        Operation::ConstInt { .. }
        | Operation::ConstBool { .. }
        | Operation::ConstDuration { .. }
        | Operation::ConstScheduleBoundary { .. }
        | Operation::ConstEntryValueDomain { .. }
        | Operation::ConstVoteDomain { .. }
        | Operation::ConstCapturedRule { .. }
        | Operation::ConstCombatMembership { .. }
        | Operation::AsObjectSet { .. }
        | Operation::ConstSubtype { .. }
        | Operation::LoadCapture { .. }
        | Operation::Query { .. }
        | Operation::ResolveRegion { .. }
        | Operation::Select { .. }
        | Operation::ValidateTarget { .. }
        | Operation::CalculateCost { .. }
        | Operation::Capture { .. }
        | Operation::CheckedSubtractFloorZero { .. }
        | Operation::CheckedAdd { .. }
        | Operation::CheckedSubtract { .. }
        | Operation::CompareInt { .. }
        | Operation::CheckedDivide { .. }
        | Operation::CheckedNegate { .. }
        | Operation::CheckedMultiply { .. }
        | Operation::AsTarget { .. } => true,
        Operation::PayCost { .. }
        | Operation::Choose { .. }
        | Operation::ProposeEvent { .. }
        | Operation::ProposeEventWithResult { .. }
        | Operation::ProposeZoneMoveThen { .. }
        | Operation::ReplaceDamage { .. }
        | Operation::NativeCall { .. }
        | Operation::ApplyAction { .. }
        | Operation::EmitContribution { .. }
        | Operation::EmitRestriction { .. }
        | Operation::If { .. }
        | Operation::ForEach { .. }
        | Operation::Simultaneous { .. }
        | Operation::Return
        | Operation::Fail { .. } => false,
    }
}

/// These proposals do not return a value or suspend an instruction. A retained
/// evaluation is recoverable only if the caller also proves that its complete
/// register/capture state agrees with reevaluation against the current state.
pub(in crate::game) fn committed_prefix_operation(operation: &Operation) -> bool {
    super::target_tap_prefix::committed(operation)
        || matches!(
            operation,
            Operation::ProposeEvent {
                kind: ProposalKind::LifeChange
                    | ProposalKind::CounterChange
                    | ProposalKind::TapState
                    | ProposalKind::Draw
                    | ProposalKind::Damage,
                ..
            } | Operation::ApplyAction {
                kind: ActionKind::CreateContinuousEffect
                    | ActionKind::SetObjectTapped
                    | ActionKind::InspectLibraryTop,
                continuation_slot: None,
                ..
            }
        )
}

/// Use the production interpreter to reconstruct values, not the event planner.
/// Earlier proposals describe effects already present in the graph's state;
/// this function never stages their mutations or replacements a second time.
pub(in crate::game) fn rebuild_scalar_prefix(
    engine: &MagicEngine,
    object: ObjectId,
    chooser: PlayerId,
    prior: &[DecisionValue],
    observations: &[SemanticScalarQueryObservation],
) -> Result<(ProgramEvaluation, bool), EngineFault> {
    if observations.len() > 128
        || observations
            .windows(2)
            .any(|pair| pair[0].instruction >= pair[1].instruction)
    {
        return Err(EngineFault::InvalidInFlightCursor);
    }
    let (evaluation, committed, _) = run(
        engine,
        object,
        chooser,
        prior,
        super::prefix_evidence::Evidence::Replay {
            observations,
            next: 0,
        },
    )?;
    Ok((evaluation, committed))
}

pub(in crate::game) fn recover_scalar_prefix(
    engine: &MagicEngine,
    object: ObjectId,
    chooser: PlayerId,
    prior: &[DecisionValue],
    retained: &ProgramEvaluation,
) -> Result<(ProgramEvaluation, bool, Vec<SemanticScalarQueryObservation>), EngineFault> {
    run(
        engine,
        object,
        chooser,
        prior,
        super::prefix_evidence::Evidence::Recover {
            retained,
            observations: Vec::new(),
        },
    )
}

fn run(
    engine: &MagicEngine,
    object: ObjectId,
    chooser: PlayerId,
    prior: &[DecisionValue],
    mut evidence: super::prefix_evidence::Evidence<'_>,
) -> Result<(ProgramEvaluation, bool, Vec<SemanticScalarQueryObservation>), EngineFault> {
    if prior.len() > 32 || !engine.rules_query().is_resolving_object(object) {
        return Err(EngineFault::InvalidInFlightCursor);
    }
    let context = super::context::Context::load(engine.rules_query(), object)?;
    let mut evaluation = context.new_evaluation(engine.rules_query())?;
    let (program, _) = engine
        .pack
        .verified_program(evaluation.program)
        .ok_or(EngineFault::AbilityProgram)?;
    let mut answers = prior.iter();
    let mut committed = false;
    let mut available: u64 = 16_384;
    // Each successful iteration consumes at least one instruction. Cap this
    // additional root/export traversal independently of a legal game's size.
    for _ in 0..1024 {
        let before = evaluation.continuation.cursor.clone();
        let (operations, index) = if let Some(frame) = before.frames.last() {
            if frame.iteration.is_some() || frame.group.is_some() {
                return Err(EngineFault::InvalidInFlightCursor);
            }
            (
                crate::game::evaluator::sequence::block_at(&program.operations, &frame.path)
                    .map_err(|_| EngineFault::InvalidInFlightCursor)?,
                frame.next,
            )
        } else {
            (program.operations.as_slice(), before.root_next)
        };
        let operation = operations
            .get(index as usize)
            .ok_or(EngineFault::InvalidInFlightCursor)?;
        if !before.frames.is_empty() && matches!(operation, Operation::Query { .. }) {
            return Err(EngineFault::InvalidInFlightCursor);
        }
        if committed_prefix_operation(operation) {
            committed = true;
        } else if !read_only_operation(operation)
            && !matches!(
                operation,
                Operation::Choose { maximum: 1, .. } | Operation::If { .. }
            )
        {
            return Err(EngineFault::InvalidInFlightCursor);
        }
        if super::target_tap_prefix::committed(operation) {
            super::target_tap_prefix::resume(
                engine,
                &context,
                object,
                &mut evaluation,
                &mut available,
            )?;
            continue;
        }
        // Execute precisely one instruction so a historical query answer is
        // restored before arithmetic, captures or later proposals consume it.
        let charged = evaluation
            .continuation
            .next_operation_work(engine.pack.ruleset(), program)
            .map_err(|_| EngineFault::ProgramEvaluation)?;
        if charged == 0 {
            return Err(EngineFault::ProgramEvaluation);
        }
        available = available
            .checked_sub(charged)
            .ok_or(EngineFault::ProgramEvaluation)?;
        let chunk = context.resume(engine.rules_query(), object, &mut evaluation, charged)?;
        let cursor = &evaluation.continuation.cursor;
        if chunk.fizzled || chunk.complete || cursor.complete || *cursor == before {
            return Err(EngineFault::InvalidInFlightCursor);
        }
        if before.frames.is_empty() {
            evidence.query(
                program,
                before.root_next,
                context.controller(),
                &mut evaluation,
            )?;
        }
        if let Some(requests) =
            super::request::evaluated_requests(&chunk.effects, context.controller())
        {
            // A pure draw has no returned value. Its mutations already appear
            // in the graph, just like a preceding life-change proposal.
            if committed_prefix_operation(operation)
                && requests.len() == 1
                && (matches!(requests.front(), Some(EvaluationRequest::Draw(_)))
                    || matches!(requests.front(), Some(EvaluationRequest::Damage(request)) if request.result.is_none() && request.progress.is_none()))
            {
                continue;
            }
            let Some(EvaluationRequest::ValueChoice(request)) = requests.front() else {
                return Err(EngineFault::InvalidInFlightCursor);
            };
            let request = *request;
            if requests.len() != 1 || request.player != chooser {
                return Err(EngineFault::InvalidInFlightCursor);
            }
            evaluation.requests = requests;
            super::request::validate(engine, &evaluation)?;
            let Some(answer) = answers.next() else {
                return Ok((evaluation, committed, evidence.finish()?));
            };
            if answer.domain() != request.domain
                || !super::value_choice::candidates(engine, request).contains(answer)
            {
                return Err(EngineFault::InvalidInFlightChoices);
            }
            evaluation.continuation.registers.values[usize::from(request.result)] =
                Some(answer.evaluation_value());
            evaluation.requests.clear();
        }
    }
    Err(EngineFault::InvalidInFlightCursor)
}

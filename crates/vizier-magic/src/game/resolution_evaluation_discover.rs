//! A bound discover action suspends the interpreter during ordinary casting.
#![forbid(clippy::wildcard_enum_match_arm)]

use super::Step;
use crate::game::command::{BoundaryPlan, InitialPlan};
use crate::game::evaluator::EvaluationContinuationExt as _;
use crate::game::in_flight::{InFlightAction, InFlightStage};
use crate::game::{EngineFault, MagicCommandMeta, MagicEngine, MagicOutcome};
use crate::state::{
    CauseRef, DiscoverInstruction, EvaluationRequest, EvaluationValue, ProgramEvaluation,
};
use vizier_core::ObjectId;
use vizier_rules::{ActionKind, DISCOVERED_CARD_CAPTURE, DISCOVERED_MANA_VALUE_CAPTURE, Operation};

pub(in crate::game) fn instruction(engine: &MagicEngine) -> Option<DiscoverInstruction> {
    pending(engine.in_flight.as_ref()?.evaluation.as_ref()?)
}

pub(super) fn pending(evaluation: &ProgramEvaluation) -> Option<DiscoverInstruction> {
    match evaluation.requests.front()? {
        EvaluationRequest::Discover(request) => Some(*request),
        EvaluationRequest::Vote(_)
        | EvaluationRequest::Bidding(_)
        | EvaluationRequest::Clash(_)
        | EvaluationRequest::CloakSubset(_)
        | EvaluationRequest::Populate(_)
        | EvaluationRequest::BasicLandSearch(_)
        | EvaluationRequest::RegionCardMove(_)
        | EvaluationRequest::Proliferate(_)
        | EvaluationRequest::AttackingCopies(_)
        | EvaluationRequest::ValueChoice(_)
        | EvaluationRequest::AdjustExistingCounters(_)
        | EvaluationRequest::Draw(_)
        | EvaluationRequest::Discard(_)
        | EvaluationRequest::ConniveDiscard(_)
        | EvaluationRequest::ConniveCounter(_)
        | EvaluationRequest::ObjectSelection(_)
        | EvaluationRequest::BoundedPlayerDraws(_)
        | EvaluationRequest::PublicLibraryPiles(_)
        | EvaluationRequest::CounterDistribution(_)
        | EvaluationRequest::StackCopy(_)
        | EvaluationRequest::Retarget(_)
        | EvaluationRequest::CounterChoice(_)
        | EvaluationRequest::SimultaneousSacrifice(_)
        | EvaluationRequest::PlayersObjectSelection(_)
        | EvaluationRequest::PhaseOutSubset(_)
        | EvaluationRequest::MiracleReveal { .. }
        | EvaluationRequest::SourceChoice(_)
        | EvaluationRequest::Damage(_)
        | EvaluationRequest::CoordinatedLandSelection(_)
        | EvaluationRequest::LibraryTopChoice(_)
        | EvaluationRequest::Scry(_)
        | EvaluationRequest::OutsideCard(_)
        | EvaluationRequest::ManaPayment(_)
        | EvaluationRequest::CounterPayment(_)
        | EvaluationRequest::PerformBlight(_)
        | EvaluationRequest::EntryDevour(_)
        | EvaluationRequest::EntryInteger(_)
        | EvaluationRequest::Venture(_)
        | EvaluationRequest::DrawCast(_)
        | EvaluationRequest::ResourcePayment(_)
        | EvaluationRequest::CalledCoinSeries(_)
        | EvaluationRequest::LibraryMillWalk(_)
        | EvaluationRequest::ObjectCoinFlips(_)
        | EvaluationRequest::RandomHandLife(_) => None,
    }
}

pub(in crate::game) fn evaluation(engine: &MagicEngine) -> Option<ProgramEvaluation> {
    instruction(engine)?;
    engine.in_flight.as_ref()?.evaluation.clone()
}

/// A recorded discover owns both captures and writes them only at completion.
/// A pending choice, including a selected face or payment, cannot supply them.
fn records_result(
    engine: &MagicEngine,
    evaluation: &ProgramEvaluation,
    request: DiscoverInstruction,
) -> Result<bool, EngineFault> {
    let (program, _) = engine
        .pack
        .verified_program(evaluation.program)
        .ok_or(EngineFault::AbilityProgram)?;
    if !program
        .required_capabilities
        .contains(&vizier_rules::Capability::CoreAction(
            ActionKind::DiscoverWithResult,
        ))
    {
        return Ok(false);
    }
    let continuation = &evaluation.continuation;
    let Some(Operation::ApplyAction {
        kind: ActionKind::DiscoverWithResult,
        inputs,
        ..
    }) = continuation.previous_instruction(program)
    else {
        return Err(EngineFault::InvalidInFlightCursor);
    };
    let [player, limit] = inputs.as_slice() else {
        return Err(EngineFault::InvalidInFlightCursor);
    };
    let values = &continuation.registers.values;
    let captures = &continuation.state.captures;
    if values.get(usize::from(player.index)) != Some(&Some(EvaluationValue::Player(request.player)))
        || !matches!(values.get(usize::from(limit.index)),
            Some(Some(EvaluationValue::Int(amount))) if (*amount).max(0) == request.limit)
        || [DISCOVERED_CARD_CAPTURE, DISCOVERED_MANA_VALUE_CAPTURE]
            .iter()
            .any(|tag| {
                captures.contains_key(tag) || continuation.state.invalid_captures.contains(tag)
            })
    {
        return Err(EngineFault::InvalidInFlightCursor);
    }
    Ok(true)
}

/// Read the public hit before cleanup invalidates its exile identity. The
/// interpreter reads these scalars only after the cast or hand move commits.
fn complete(
    engine: &MagicEngine,
    object: ObjectId,
    evaluation: &mut ProgramEvaluation,
) -> Result<(), EngineFault> {
    let request = pending(evaluation).ok_or(EngineFault::InvalidInFlightCursor)?;
    if records_result(engine, evaluation, request)? {
        let value = crate::game::cascade::discovered_mana_value(engine, object, request.limit)?;
        let captures = &mut evaluation.continuation.state.captures;
        captures.insert(
            DISCOVERED_CARD_CAPTURE,
            EvaluationValue::Bool(value.is_some()),
        );
        captures.insert(
            DISCOVERED_MANA_VALUE_CAPTURE,
            EvaluationValue::Int(value.unwrap_or_default()),
        );
    }
    evaluation.requests.pop_front();
    Ok(())
}

pub(super) fn validate(
    engine: &MagicEngine,
    cursor: &InFlightAction,
    request: DiscoverInstruction,
) -> Result<(), EngineFault> {
    let evaluation = cursor
        .evaluation
        .as_ref()
        .ok_or(EngineFault::InvalidInFlightCursor)?;
    records_result(engine, evaluation, request)?;
    let object = engine
        .active_flow()
        .stack
        .live_resolving()
        .ok_or(EngineFault::InvalidInFlightCursor)?;
    if matches!(
        cursor.subject,
        crate::game::in_flight::InFlightSubject::Cast(_)
            | crate::game::in_flight::InFlightSubject::CastBack(_)
    ) {
        return crate::game::cascade::cast_context(engine, cursor.subject.object(), request.player)
            .map(|_| ())
            .ok_or(EngineFault::InvalidInFlightCursor);
    }
    if request.player != cursor.decision_player
        || request.limit < 0
        || !matches!(&cursor.stage, InFlightStage::ObjectChoice { candidates, chosen }
            if chosen.is_empty() && crate::game::cascade::current_candidates(engine, object).as_ref() == Some(candidates))
    {
        return Err(EngineFault::InvalidInFlightCursor);
    }
    Ok(())
}

pub(super) fn step(
    view: &MagicEngine,
    object: ObjectId,
    evaluation: &mut ProgramEvaluation,
    cause: CauseRef,
    request: DiscoverInstruction,
) -> Result<Step, EngineFault> {
    let mut staged = view.clone();
    let mut cursor = InFlightAction::for_resolution_object_choice(
        &view.state,
        MagicCommandMeta {
            match_id: view.match_id(),
            command_id: vizier_core::ClientCommandId(0),
            actor: vizier_core::ActorId(u64::from(request.player.0)),
            player: request.player,
            base_revision: view.state.revision,
            origin: crate::game::CommandOrigin::Player,
        },
        object,
        request.player,
        Vec::new(),
    )?;
    cursor.evaluation = Some(evaluation.clone());
    staged.in_flight = Some(cursor);
    let (mut staged, mut initial) = crate::game::cascade::exile_evaluated(&staged, cause, object)?;
    let candidates = crate::game::cascade::current_candidates(&staged, object)
        .ok_or(EngineFault::ProgramEvaluation)?;
    if !candidates.is_empty() {
        return Ok(Step {
            state: staged.state,
            initial,
            events: Vec::new(),
            decision: Some((
                request.player,
                InFlightStage::ObjectChoice {
                    candidates,
                    chosen: Vec::new(),
                },
            )),
            pending: None,
            complete: false,
            work_required: None,
        });
    }
    complete(&staged, object, evaluation)?;
    let cleanup = crate::game::cascade::cleanup_evaluated(&staged, object)?;
    let (state, events) = staged.preview_initial_mutations(
        &staged.state,
        crate::state::RulesSource::Object(crate::state::ObjectReference::Live(object)),
        cause,
        cleanup.mutations.clone(),
    )?;
    staged.state = state;
    initial.mutations.extend(cleanup.mutations);
    Ok(Step {
        state: staged.state,
        initial,
        events,
        decision: None,
        pending: None,
        complete: false,
        work_required: None,
    })
}

pub(in crate::game) fn resume(
    engine: &mut MagicEngine,
    meta: MagicCommandMeta,
    object: ObjectId,
    mut evaluation: ProgramEvaluation,
    initial: InitialPlan,
) -> MagicOutcome {
    if let Err(error) = complete(engine, object, &mut evaluation) {
        return crate::game::command::faulted(error);
    }
    super::run(
        engine,
        meta,
        object,
        evaluation,
        Some(super::Prefix::FinishInitial(initial)),
    )
}

pub(in crate::game) fn resume_cast(
    engine: &mut MagicEngine,
    meta: MagicCommandMeta,
    object: ObjectId,
    evaluation: ProgramEvaluation,
    plan: BoundaryPlan,
) -> MagicOutcome {
    resume(
        engine,
        meta,
        object,
        evaluation,
        crate::game::command::initial_mutations(plan),
    )
}

/// Rebuild a direct procedure's cursor from its pinned, side-effect-free prefix.
pub(in crate::game) fn rebuild_direct(
    engine: &MagicEngine,
    object: ObjectId,
) -> Result<ProgramEvaluation, EngineFault> {
    let context = super::context::Context::load(engine.rules_query(), object)?;
    if let Some(evaluation) = rebuild_staged(engine, &context, object)? {
        return Ok(evaluation);
    }
    let (program, _) = engine
        .pack
        .verified_program(context.program())
        .ok_or(EngineFault::AbilityProgram)?;
    let energy = vizier_content_magic::energy_cast::is_procedure(program);
    if !energy
        && vizier_content_magic::discover_limit(program).is_none()
        && !vizier_content_magic::is_computed_discover_program(program)
    {
        return Err(EngineFault::InvalidInFlightCursor);
    }
    let mut evaluation = context.new_evaluation(engine.rules_query())?;
    if energy {
        // Reconstruct the consumed, statically decoded counter instruction.
        // The interpreter yields effects here; reconstruction never commits them.
        let prefix = context.resume(engine.rules_query(), object, &mut evaluation, u64::MAX)?;
        if !matches!(prefix.effects.as_slice(), [crate::game::evaluator::ProgramEffect::CounterChange { counter_kind, amount, .. }]
            if *counter_kind == vizier_content_magic::CounterKind::Energy.runtime_tag()
                && u32::try_from(*amount).ok() == vizier_content_magic::energy_cast::amount(program))
        {
            return Err(EngineFault::InvalidInFlightCursor);
        }
    }
    let chunk = context.resume(engine.rules_query(), object, &mut evaluation, u64::MAX)?;
    let [crate::game::evaluator::ProgramEffect::ResolveDiscover { player, limit }] =
        chunk.effects.as_slice()
    else {
        return Err(EngineFault::InvalidInFlightCursor);
    };
    evaluation
        .requests
        .push_back(EvaluationRequest::Discover(DiscoverInstruction {
            player: *player,
            limit: *limit,
        }));
    Ok(evaluation)
}

/// Rebuild a discover that a staged sequence waits at. The record of the pause
/// gives the completed instructions (rule 608.2c), so none runs again. The
/// result is empty for a program that is not such a sequence.
fn rebuild_staged(
    engine: &MagicEngine,
    context: &super::context::Context<'_>,
    object: ObjectId,
) -> Result<Option<ProgramEvaluation>, EngineFault> {
    let discovers = |operation: &Operation| {
        matches!(
            operation,
            Operation::ApplyAction {
                kind: ActionKind::Discover | ActionKind::DiscoverWithResult,
                ..
            }
        )
    };
    let position = super::modal_prefix::position(engine, context, object, None, &discovers)?;
    let mut evaluation = super::modal_prefix::rebuild(engine, object, position)?;
    let (program, _) = engine
        .pack
        .verified_program(evaluation.program)
        .ok_or(EngineFault::AbilityProgram)?;
    if !vizier_content_magic::is_staged_discover_program(program) {
        return Ok(None);
    }
    super::staged_prefix::reach(engine, context, object, &mut evaluation, &discovers)?;
    let chunk = context.resume(engine.rules_query(), object, &mut evaluation, u64::MAX)?;
    let [crate::game::evaluator::ProgramEffect::ResolveDiscover { player, limit }] =
        chunk.effects.as_slice()
    else {
        return Err(EngineFault::InvalidInFlightCursor);
    };
    evaluation
        .requests
        .push_back(EvaluationRequest::Discover(DiscoverInstruction {
            player: *player,
            limit: *limit,
        }));
    Ok(Some(evaluation))
}

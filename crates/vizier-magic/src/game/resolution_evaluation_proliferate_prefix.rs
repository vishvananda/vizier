//! Rederive a linear repetition continuation without recommitting its prefix.
#![forbid(clippy::wildcard_enum_match_arm)]
use crate::game::evaluator::EvaluationContinuationExt as _;
use crate::game::{EngineFault, MagicEngine};
use crate::state::{EvaluationRequest, EvaluationValue, ProgramEvaluation, ProliferateInstruction};
use vizier_core::{ObjectId, PlayerId};
use vizier_rules::{ActionKind, Operation, ProposalKind};

pub(in crate::game) fn rebuild(
    engine: &MagicEngine,
    object: ObjectId,
    chooser: PlayerId,
    remaining: i64,
    completed: i64,
) -> Result<ProgramEvaluation, EngineFault> {
    rebuild_at_mode(
        engine,
        object,
        chooser,
        remaining,
        completed,
        super::modal_prefix::retained_position(engine, object),
    )
}

pub(in crate::game) fn rebuild_at_mode(
    engine: &MagicEngine,
    object: ObjectId,
    chooser: PlayerId,
    remaining: i64,
    completed: i64,
    mode_position: Option<u32>,
) -> Result<ProgramEvaluation, EngineFault> {
    rebuild_repetition_at_mode(
        engine,
        object,
        chooser,
        remaining,
        completed,
        ActionKind::Proliferate,
        mode_position,
    )
}

pub(in crate::game) fn rebuild_populate(
    engine: &MagicEngine,
    object: ObjectId,
    chooser: PlayerId,
    remaining: i64,
) -> Result<ProgramEvaluation, EngineFault> {
    rebuild_repetition(engine, object, chooser, remaining, ActionKind::Populate)
}

/// The wait of a copy instruction for its new targets.
pub(super) fn rebuild_stack_copy(
    engine: &MagicEngine,
    object: ObjectId,
    chooser: PlayerId,
) -> Result<ProgramEvaluation, EngineFault> {
    rebuild_repetition(engine, object, chooser, 1, ActionKind::CopyStackObject)
}

pub(super) fn rebuild_retarget(
    engine: &MagicEngine,
    object: ObjectId,
    chooser: PlayerId,
) -> Result<ProgramEvaluation, EngineFault> {
    rebuild_repetition(engine, object, chooser, 1, ActionKind::RetargetStackObject)
}

pub(in crate::game) fn rebuild_venture(
    engine: &MagicEngine,
    object: ObjectId,
    chooser: PlayerId,
) -> Result<ProgramEvaluation, EngineFault> {
    let kind = match &engine
        .rules_query()
        .resolution_object(object)
        .ok_or(EngineFault::StackObject)?
        .role
    {
        crate::state::ObjectRole::InherentAbility(ability)
            if ability.kind == crate::state::InherentAbilityKind::VentureIntoUndercity =>
        {
            ActionKind::VentureIntoUndercity
        }
        crate::state::ObjectRole::ZoneCard
        | crate::state::ObjectRole::Permanent(_)
        | crate::state::ObjectRole::Spell(_)
        | crate::state::ObjectRole::StackAbility(_)
        | crate::state::ObjectRole::InherentAbility(_)
        | crate::state::ObjectRole::Emblem { .. } => ActionKind::VentureIntoDungeon,
    };
    rebuild_repetition(engine, object, chooser, 1, kind)
}

fn rebuild_repetition(
    engine: &MagicEngine,
    object: ObjectId,
    chooser: PlayerId,
    remaining: i64,
    kind: ActionKind,
) -> Result<ProgramEvaluation, EngineFault> {
    rebuild_repetition_at_mode(
        engine,
        object,
        chooser,
        remaining,
        0,
        kind,
        super::modal_prefix::retained_position(engine, object),
    )
}

fn rebuild_repetition_at_mode(
    engine: &MagicEngine,
    object: ObjectId,
    chooser: PlayerId,
    remaining: i64,
    completed: i64,
    kind: ActionKind,
    mode_position: Option<u32>,
) -> Result<ProgramEvaluation, EngineFault> {
    if remaining <= 0 || completed < 0 || !engine.rules_query().is_resolving_object(object) {
        return Err(EngineFault::InvalidInFlightCursor);
    }
    let context = super::context::Context::load(engine.rules_query(), object)?;
    let position = super::modal_prefix::position(
        engine,
        &context,
        object,
        mode_position,
        &|operation| matches!(operation, Operation::ApplyAction { kind: actual, .. } if *actual == kind),
    )?;
    let mut evaluation = super::modal_prefix::rebuild(engine, object, position)?;
    let (program, _) = engine
        .pack
        .verified_program(evaluation.program)
        .ok_or(EngineFault::AbilityProgram)?;
    let staged = super::staged_prefix::start(
        engine,
        &context,
        object,
        &mut evaluation,
        &|operation| matches!(operation, Operation::ApplyAction { kind: actual, .. } if *actual == kind),
    )?;
    if !staged
        && kind == ActionKind::Populate
        && program.operations.iter().any(|op| {
            matches!(
                op,
                Operation::ApplyAction {
                    kind: ActionKind::RelocateObject,
                    ..
                }
            )
        })
    {
        return super::relocation_prefix::rebuild_populate(engine, object, chooser, remaining);
    }
    if kind == ActionKind::Proliferate
        && program
            .captures
            .iter()
            .any(|capture| capture.tag == vizier_rules::PROLIFERATE_TOTAL_CAPTURE)
    {
        if !staged {
            return Err(EngineFault::InvalidInFlightChoices);
        }
        let request = ProliferateInstruction {
            controller: chooser,
            remaining,
            completed,
        };
        if restore_computed(engine, program, &mut evaluation, request)? {
            super::request::validate(engine, &evaluation)?;
            return Ok(evaluation);
        }
    }
    let mut available = 16_384u64;
    for _ in 0..1024 {
        let (depth, before) = super::staged_prefix::place(&evaluation.continuation.cursor);
        let operation = evaluation
            .continuation
            .next_instruction(program)
            .map_err(|_| EngineFault::InvalidInFlightCursor)?;
        let terminal = matches!(
            operation,
            Operation::ApplyAction {
                kind: actual,
                ..
            } if *actual == kind
        );
        // Draw and the scalar proposals return no hidden card identity to a
        // register. Their mutations already belong to the graph; discard the
        // dry interpreter proposals rather than drawing or changing state again.
        if !terminal
            && !super::read_only_operation(operation)
            && !super::committed_prefix_operation(operation)
            && !matches!(
                operation,
                Operation::ProposeEvent {
                    kind: ProposalKind::Draw,
                    ..
                }
            )
        {
            return Err(EngineFault::InvalidInFlightCursor);
        }
        let work = evaluation
            .continuation
            .next_operation_work(engine.pack.ruleset(), program)
            .map_err(|_| EngineFault::ProgramEvaluation)?;
        if work == 0 {
            return Err(EngineFault::ProgramEvaluation);
        }
        available = available
            .checked_sub(work)
            .ok_or(EngineFault::ProgramEvaluation)?;
        let chunk = context.resume(engine.rules_query(), object, &mut evaluation, work)?;
        let cursor = &evaluation.continuation.cursor;
        if chunk.fizzled
            || chunk.complete
            || cursor.complete
            || super::staged_prefix::place(cursor) != (depth, before + 1)
        {
            return Err(EngineFault::InvalidInFlightCursor);
        }
        if terminal {
            let mut requests =
                super::request::evaluated_requests(&chunk.effects, context.controller())
                    .ok_or(EngineFault::InvalidInFlightCursor)?;
            if requests.len() != 1 {
                return Err(EngineFault::InvalidInFlightChoices);
            }
            match requests
                .front_mut()
                .ok_or(EngineFault::InvalidInFlightChoices)?
            {
                EvaluationRequest::Proliferate(request)
                    if kind == ActionKind::Proliferate
                        && request.controller == chooser
                        && remaining.checked_add(completed) == Some(request.remaining) =>
                {
                    request.remaining = remaining;
                    request.completed = completed;
                }
                EvaluationRequest::Populate(request)
                    if kind == ActionKind::Populate
                        && request.controller == chooser
                        && remaining <= request.remaining =>
                {
                    request.remaining = remaining;
                }
                EvaluationRequest::StackCopy(request)
                    if kind == ActionKind::CopyStackObject && request.controller == chooser => {}
                EvaluationRequest::Retarget(request)
                    if kind == ActionKind::RetargetStackObject
                        && request.deciding_player() == chooser => {}
                EvaluationRequest::Venture(request)
                    if matches!(
                        kind,
                        ActionKind::VentureIntoDungeon | ActionKind::VentureIntoUndercity
                    ) && request.player == chooser => {}
                EvaluationRequest::Discover(_)
                | EvaluationRequest::Clash(_)
                | EvaluationRequest::Vote(_)
                | EvaluationRequest::PerformBlight(_)
                | EvaluationRequest::CloakSubset(_)
                | EvaluationRequest::Populate(_)
                | EvaluationRequest::Proliferate(_)
                | EvaluationRequest::OutsideCard(_)
                | EvaluationRequest::ManaPayment(_)
                | EvaluationRequest::CounterPayment(_)
                | EvaluationRequest::EntryDevour(_)
                | EvaluationRequest::EntryInteger(_)
                | EvaluationRequest::DrawCast(_)
                | EvaluationRequest::ResourcePayment(_)
                | EvaluationRequest::Venture(_)
                | EvaluationRequest::BasicLandSearch(_)
                | EvaluationRequest::AttackingCopies(_)
                | EvaluationRequest::RegionCardMove(_)
                | EvaluationRequest::ValueChoice(_)
                | EvaluationRequest::AdjustExistingCounters(_)
                | EvaluationRequest::Draw(_)
                | EvaluationRequest::Discard(_)
                | EvaluationRequest::ConniveDiscard(_)
                | EvaluationRequest::ConniveCounter(_)
                | EvaluationRequest::ObjectSelection(_)
                | EvaluationRequest::Bidding(_)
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
                | EvaluationRequest::CalledCoinSeries(_)
                | EvaluationRequest::LibraryMillWalk(_)
                | EvaluationRequest::ObjectCoinFlips(_)
                | EvaluationRequest::RandomHandLife(_) => {
                    return Err(EngineFault::InvalidInFlightChoices);
                }
            }
            evaluation.requests = requests;
            super::request::validate(engine, &evaluation)?;
            return Ok(evaluation);
        }
    }
    Err(EngineFault::InvalidInFlightCursor)
}

/// Resume a captured instruction without running its count expression or
/// replacement rules against the board after an earlier choice (608.2h).
/// The staged record supplies both integers independently of the progress
/// in the decision. Only multiplication can replace this count (614.1a).
fn restore_computed(
    engine: &MagicEngine,
    program: &vizier_rules::Program,
    evaluation: &mut ProgramEvaluation,
    request: ProliferateInstruction,
) -> Result<bool, EngineFault> {
    let continuation = &mut evaluation.continuation;
    let mut after = continuation.cursor.clone();
    after
        .advance()
        .map_err(|_| EngineFault::InvalidInFlightCursor)?;
    let position =
        super::staged_prefix::waiting_position(&after).ok_or(EngineFault::InvalidInFlightCursor)?;
    let Some(count) = vizier_rules::choice_prefix::proliferation_count(program, &position) else {
        return Ok(false);
    };
    let Operation::ApplyAction { inputs, .. } = continuation
        .next_instruction(program)
        .map_err(|_| EngineFault::InvalidInFlightCursor)?
    else {
        return Err(EngineFault::InvalidInFlightCursor);
    };
    let [actor, _] = inputs.as_slice() else {
        return Err(EngineFault::InvalidInFlightChoices);
    };
    let tag = vizier_rules::PROLIFERATE_TOTAL_CAPTURE;
    let read = |index: u16| {
        continuation
            .registers
            .values
            .get(usize::from(index))?
            .as_ref()
    };
    let Some(EvaluationValue::Int(base)) = read(count.index) else {
        return Err(EngineFault::InvalidInFlightChoices);
    };
    let Some(EvaluationValue::Int(total)) = continuation.state.captures.get(&tag) else {
        return Err(EngineFault::InvalidInFlightChoices);
    };
    if read(actor.index) != Some(&EvaluationValue::Player(request.controller))
        || inputs
            .iter()
            .any(|input| continuation.state.invalid_registers.contains(&input.index))
        || continuation.state.invalid_captures.contains(&tag)
        || !(1..=i64::from(vizier_rules::MAXIMUM_BOUNDED_ITEMS)).contains(base)
        || request.total() != Some(*total)
        || total % base != 0
    {
        return Err(EngineFault::InvalidInFlightChoices);
    }
    let work = continuation
        .next_operation_work(engine.pack.ruleset(), program)
        .map_err(|_| EngineFault::ProgramEvaluation)?;
    continuation.state.remaining_work = continuation
        .state
        .remaining_work
        .checked_sub(work)
        .ok_or(EngineFault::ProgramEvaluation)?;
    continuation.cursor = after;
    evaluation
        .requests
        .push_back(EvaluationRequest::Proliferate(request));
    Ok(true)
}

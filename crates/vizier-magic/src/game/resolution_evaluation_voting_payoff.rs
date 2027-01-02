//! Reconstruct only the live suffix of a canonical completed-ballot payoff.
//! Earlier mutations belong to the observed state, never to this reconstruction.
#![forbid(clippy::wildcard_enum_match_arm)]
use super::context::Context;
use crate::game::evaluator::EvaluationContinuationExt as _;
use crate::game::{EngineFault, MagicEngine};
use crate::state::{EvaluationRequest, ProgramEvaluation, VotingInstruction};
use crate::{SemanticVotingPayoff, VotingPayoffStage};
use vizier_content_magic::voting_payoff_program::{PayoffKind, decode};
use vizier_core::ObjectId;
use vizier_rules::{Operation, SELECTED_OBJECTS_CAPTURE};

#[path = "resolution_evaluation_voting_payoff_work.rs"]
mod work;

pub(in crate::game) fn recover(
    engine: &MagicEngine,
    object: ObjectId,
    retained: &ProgramEvaluation,
) -> Result<SemanticVotingPayoff, EngineFault> {
    let vote = retained
        .completed_vote
        .as_deref()
        .ok_or(EngineFault::InvalidInFlightCursor)?;
    let ballots = vote
        .ballots
        .as_ref()
        .filter(|b| b.is_complete())
        .ok_or(EngineFault::InvalidInFlightCursor)?;
    let outer = retained
        .continuation
        .cursor
        .frames
        .first()
        .ok_or(EngineFault::InvalidInFlightCursor)?;
    let index = outer
        .iteration
        .as_ref()
        .and_then(|i| i.next.checked_sub(1))
        .ok_or(EngineFault::InvalidInFlightCursor)?;
    let stage = match retained.requests.front() {
        Some(EvaluationRequest::ObjectSelection(_)) => VotingPayoffStage::Selection,
        Some(EvaluationRequest::Discard(_)) => VotingPayoffStage::Discard,
        Some(
            EvaluationRequest::Vote(_)
            | EvaluationRequest::AttackingCopies(_)
            | EvaluationRequest::OutsideCard(_)
            | EvaluationRequest::Clash(_)
            | EvaluationRequest::ManaPayment(_)
            | EvaluationRequest::CounterPayment(_)
            | EvaluationRequest::EntryDevour(_)
            | EvaluationRequest::EntryInteger(_)
            | EvaluationRequest::BasicLandSearch(_)
            | EvaluationRequest::RegionCardMove(_)
            | EvaluationRequest::PerformBlight(_)
            | EvaluationRequest::Populate(_)
            | EvaluationRequest::Proliferate(_)
            | EvaluationRequest::Venture(_)
            | EvaluationRequest::ResourcePayment(_)
            | EvaluationRequest::ValueChoice(_)
            | EvaluationRequest::AdjustExistingCounters(_)
            | EvaluationRequest::CloakSubset(_)
            | EvaluationRequest::Draw(_)
            | EvaluationRequest::MiracleReveal { .. }
            | EvaluationRequest::DrawCast(_)
            | EvaluationRequest::Discover(_)
            | EvaluationRequest::ConniveDiscard(_)
            | EvaluationRequest::ConniveCounter(_)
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
            | EvaluationRequest::SourceChoice(_)
            | EvaluationRequest::Damage(_)
            | EvaluationRequest::CoordinatedLandSelection(_)
            | EvaluationRequest::LibraryTopChoice(_)
            | EvaluationRequest::Scry(_)
            | EvaluationRequest::CalledCoinSeries(_)
            | EvaluationRequest::LibraryMillWalk(_)
            | EvaluationRequest::ObjectCoinFlips(_)
            | EvaluationRequest::RandomHandLife(_),
        )
        | None => return Err(EngineFault::InvalidInFlightCursor),
    };
    let progress = SemanticVotingPayoff {
        voters: ballots.ballots().map(|(v, _)| *v).collect(),
        answers: ballots
            .ballots()
            .map(|(_, answer)| {
                ballots
                    .alternatives()
                    .iter()
                    .position(|candidate| Some(candidate) == answer)
                    .and_then(|index| u16::try_from(index).ok())
                    .ok_or(EngineFault::InvalidInFlightCursor)
            })
            .collect::<Result<_, _>>()?,
        index,
        stage,
    };
    let rebuilt = rebuild(engine, object, &progress)?;
    let (program, _) = engine
        .pack
        .verified_program(retained.program)
        .ok_or(EngineFault::AbilityProgram)?;
    let spec = decode(program).ok_or(EngineFault::InvalidInFlightCursor)?;
    if retained.continuation.state.remaining_work < work::bound(engine, program, retained)? {
        return Err(EngineFault::ProgramEvaluation);
    }
    let mut actual = retained.clone();
    let mut expected = rebuilt;
    for e in [&mut actual, &mut expected] {
        // Exact equality with the canonical builder proves that these outputs
        // are overwritten before any suffix consumer. No historical selection
        // or effect target is exported as a live mutation identity.
        let first_dead = match spec.kind {
            PayoffKind::OpponentResources => 10,
            PayoffKind::VoterTurnsControl { .. } => 9,
        };
        for (index, value) in e.continuation.registers.values.iter_mut().enumerate() {
            if index >= first_dead
                || (matches!(spec.kind, PayoffKind::VoterTurnsControl { .. }) && index == 7)
            {
                *value = None;
                e.continuation
                    .state
                    .invalid_registers
                    .remove(&u16::try_from(index).map_err(|_| EngineFault::InvalidInFlightCursor)?);
            }
        }
        for tag in [SELECTED_OBJECTS_CAPTURE].into_iter().chain(
            matches!(spec.kind, PayoffKind::VoterTurnsControl { .. })
                .then_some([0, 1])
                .into_iter()
                .flatten(),
        ) {
            e.continuation.state.captures.remove(&tag);
            e.continuation.state.invalid_captures.remove(&tag);
        }
        while e.continuation.registers.values.last() == Some(&None) {
            e.continuation.registers.values.pop();
        }
        e.continuation.state.remaining_work = 0;
    }
    if !super::same_read(engine, &expected, &actual) {
        return Err(EngineFault::InvalidInFlightCursor);
    }
    Ok(progress)
}

pub(in crate::game) fn rebuild(
    engine: &MagicEngine,
    object: ObjectId,
    progress: &SemanticVotingPayoff,
) -> Result<ProgramEvaluation, EngineFault> {
    let context = Context::load(engine.rules_query(), object)?;
    let mut e = super::rebuild_voting_prefix(engine, object)?;
    let (program, report) = engine
        .pack
        .verified_program(e.program)
        .ok_or(EngineFault::AbilityProgram)?;
    let spec = decode(program).ok_or(EngineFault::InvalidInFlightCursor)?;
    let mut vote = take_vote(&mut e)?;
    restore_ballots(engine, &mut vote, progress)?;
    // A public vote: each voter is asked what they voted for.
    let ballots = vote
        .ballots
        .as_ref()
        .ok_or(EngineFault::InvalidInFlightCursor)?;
    super::voting::captures::per_option(engine, (ballots, ballots), &mut e)?;
    e.completed_vote = Some(vote);
    for _ in 0..2 {
        step(engine, object, &context, &mut e, false)?;
    }
    if matches!(spec.kind, PayoffKind::OpponentResources) {
        step(engine, object, &context, &mut e, false)?; // Current public turn order.
    } else {
        // The verified extra-turn loop has no result and cannot affect the
        // money-voter suffix. Its granted turns already belong to the graph.
        e.continuation
            .cursor
            .advance()
            .map_err(|_| EngineFault::InvalidInFlightCursor)?;
    }
    let Operation::ForEach {
        item, operations, ..
    } = &program.operations[6]
    else {
        return Err(EngineFault::InvalidInFlightCursor);
    };
    step(engine, object, &context, &mut e, false)?;
    let iteration = e
        .continuation
        .cursor
        .frames
        .first_mut()
        .and_then(|f| f.iteration.as_mut())
        .ok_or(EngineFault::InvalidInFlightCursor)?;
    let participant = iteration
        .values
        .get(progress.index as usize)
        .cloned()
        .ok_or(EngineFault::InvalidInFlightChoices)?;
    iteration.next = progress
        .index
        .checked_add(1)
        .ok_or(EngineFault::InvalidInFlightChoices)?;
    e.continuation.registers.values[usize::from(item.index)] = Some(participant);
    let body = match spec.kind {
        PayoffKind::OpponentResources => {
            step(engine, object, &context, &mut e, false)?;
            step(engine, object, &context, &mut e, false)?;
            let Operation::If {
                then_operations, ..
            } = &operations[1]
            else {
                return Err(EngineFault::InvalidInFlightCursor);
            };
            if e.continuation.cursor.frames.len() != 2 {
                return Err(EngineFault::InvalidInFlightChoices);
            }
            then_operations
        }
        PayoffKind::VoterTurnsControl { .. } => {
            if progress.stage != VotingPayoffStage::Selection {
                return Err(EngineFault::InvalidInFlightChoices);
            }
            operations
        }
    };
    let terminal = match progress.stage {
        VotingPayoffStage::Selection => body
            .iter()
            .position(|op| {
                matches!(
                    op,
                    Operation::ApplyAction {
                        kind: vizier_rules::ActionKind::ObjectSelection,
                        ..
                    }
                )
            })
            .ok_or(EngineFault::InvalidInFlightCursor)?,
        VotingPayoffStage::Discard => {
            let next = body
                .len()
                .checked_sub(1)
                .ok_or(EngineFault::InvalidInFlightCursor)?;
            e.continuation
                .cursor
                .frames
                .last_mut()
                .ok_or(EngineFault::InvalidInFlightCursor)?
                .next = u32::try_from(next).map_err(|_| EngineFault::InvalidInFlightCursor)?;
            next
        }
    };
    if progress.stage == VotingPayoffStage::Selection {
        for _ in 0..terminal {
            step(engine, object, &context, &mut e, false)?;
        }
    }
    step(engine, object, &context, &mut e, true)?;
    e.continuation
        .validate_for_program(program, report)
        .map_err(|_| EngineFault::InvalidInFlightCursor)?;
    super::request::validate(engine, &e)?;
    Ok(e)
}

fn restore_ballots(
    engine: &MagicEngine,
    vote: &mut VotingInstruction,
    progress: &SemanticVotingPayoff,
) -> Result<(), EngineFault> {
    let schedule = super::voting::fresh(engine, vote)?;
    let mut ballots = schedule.ballots;
    vote.optional_ballots = schedule.optional_ballots;
    if progress.voters.len() != progress.answers.len()
        || ballots
            .ballots()
            .map(|(v, _)| *v)
            .ne(progress.voters.iter().copied())
    {
        return Err(EngineFault::InvalidInFlightChoices);
    }
    for (voter, answer) in progress.voters.iter().zip(&progress.answers) {
        let choice = ballots
            .alternatives()
            .get(usize::from(*answer))
            .cloned()
            .ok_or(EngineFault::InvalidInFlightChoices)?;
        ballots
            .cast(voter, choice)
            .map_err(|_| EngineFault::InvalidInFlightChoices)?;
    }
    if !ballots.is_complete() {
        return Err(EngineFault::InvalidInFlightChoices);
    }
    vote.ballots = Some(ballots);
    Ok(())
}

fn step(
    engine: &MagicEngine,
    object: ObjectId,
    context: &Context<'_>,
    e: &mut ProgramEvaluation,
    terminal: bool,
) -> Result<(), EngineFault> {
    let (program, _) = engine
        .pack
        .verified_program(e.program)
        .ok_or(EngineFault::AbilityProgram)?;
    let work = e
        .continuation
        .next_operation_work(engine.pack.ruleset(), program)
        .map_err(|_| EngineFault::ProgramEvaluation)?;
    if work == 0 {
        return Err(EngineFault::ProgramEvaluation);
    }
    let chunk = context.resume(engine.rules_query(), object, e, work)?;
    if chunk.complete || chunk.fizzled {
        return Err(EngineFault::InvalidInFlightCursor);
    }
    if terminal {
        e.requests = super::request::evaluated_requests(&chunk.effects, context.controller())
            .ok_or(EngineFault::InvalidInFlightCursor)?;
    } else if !chunk.effects.is_empty() {
        return Err(EngineFault::InvalidInFlightCursor);
    }
    Ok(())
}

fn take_vote(e: &mut ProgramEvaluation) -> Result<Box<VotingInstruction>, EngineFault> {
    match e.requests.pop_front() {
        Some(EvaluationRequest::Vote(vote)) => Ok(vote),
        Some(
            EvaluationRequest::ObjectSelection(_)
            | EvaluationRequest::AttackingCopies(_)
            | EvaluationRequest::OutsideCard(_)
            | EvaluationRequest::Clash(_)
            | EvaluationRequest::ManaPayment(_)
            | EvaluationRequest::CounterPayment(_)
            | EvaluationRequest::EntryDevour(_)
            | EvaluationRequest::EntryInteger(_)
            | EvaluationRequest::BasicLandSearch(_)
            | EvaluationRequest::RegionCardMove(_)
            | EvaluationRequest::PerformBlight(_)
            | EvaluationRequest::Populate(_)
            | EvaluationRequest::Proliferate(_)
            | EvaluationRequest::Venture(_)
            | EvaluationRequest::ResourcePayment(_)
            | EvaluationRequest::ValueChoice(_)
            | EvaluationRequest::AdjustExistingCounters(_)
            | EvaluationRequest::CloakSubset(_)
            | EvaluationRequest::Draw(_)
            | EvaluationRequest::MiracleReveal { .. }
            | EvaluationRequest::DrawCast(_)
            | EvaluationRequest::Discard(_)
            | EvaluationRequest::Discover(_)
            | EvaluationRequest::ConniveDiscard(_)
            | EvaluationRequest::ConniveCounter(_)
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
            | EvaluationRequest::SourceChoice(_)
            | EvaluationRequest::Damage(_)
            | EvaluationRequest::CoordinatedLandSelection(_)
            | EvaluationRequest::LibraryTopChoice(_)
            | EvaluationRequest::Scry(_)
            | EvaluationRequest::CalledCoinSeries(_)
            | EvaluationRequest::LibraryMillWalk(_)
            | EvaluationRequest::ObjectCoinFlips(_)
            | EvaluationRequest::RandomHandLife(_),
        )
        | None => Err(EngineFault::InvalidInFlightCursor),
    }
}

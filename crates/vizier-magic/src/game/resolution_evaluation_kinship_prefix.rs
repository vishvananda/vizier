//! Rebuild the revealed kinship discard continuation without repeating a reveal.
#![forbid(clippy::wildcard_enum_match_arm)]
use crate::game::evaluator::EvaluationContinuationExt as _;
use crate::game::{EngineFault, MagicEngine};
use crate::state::{EvaluationRequest, EvaluationValue, ProgramEvaluation};
use vizier_core::{ObjectId, PlayerId};
use vizier_rules::ScalarChoiceKind;

pub(super) fn try_rebuild(
    engine: &MagicEngine,
    object: ObjectId,
    player: Option<PlayerId>,
) -> Option<Result<ProgramEvaluation, EngineFault>> {
    let context = super::context::Context::load(engine.rules_query(), object).ok()?;
    let program = engine.pack.verified_program(context.program())?.0;
    vizier_content_magic::kinship::is_discard(program).then(|| rebuild(engine, object, player))
}

fn rebuild(
    engine: &MagicEngine,
    object: ObjectId,
    player: Option<PlayerId>,
) -> Result<ProgramEvaluation, EngineFault> {
    if !engine.rules_query().is_resolving_object(object) {
        return Err(EngineFault::InvalidInFlightCursor);
    }
    let query = engine.rules_query();
    let context = super::context::Context::load(query, object)?;
    let mut evaluation = context.new_evaluation(query)?;
    let mut answers = 0;
    let mut available = 16_384u64;
    for _ in 0..1024 {
        let (program, _) = engine
            .pack
            .verified_program(evaluation.program)
            .ok_or(EngineFault::AbilityProgram)?;
        // A completed loop body has no next leaf until the production cursor
        // unwinds its frames. Give that dry traversal one unit, then price
        // the next instruction from the resulting cursor on the next slice.
        let work = evaluation
            .continuation
            .next_operation_work(engine.pack.ruleset(), program)
            .unwrap_or(1);
        if work == 0 {
            return Err(EngineFault::InvalidInFlightCursor);
        }
        available = available
            .checked_sub(work)
            .ok_or(EngineFault::ProgramEvaluation)?;
        let chunk = context.resume(query, object, &mut evaluation, work)?;
        if chunk.complete || chunk.fizzled {
            return Err(EngineFault::InvalidInFlightCursor);
        }
        // The prefix contains only output-free inspection/reveal proposals.
        // Discard their dry effects; the revealed top is already in the graph.
        if let Some(requests) =
            super::request::evaluated_requests(&chunk.effects, context.controller())
        {
            match requests.front() {
                Some(EvaluationRequest::ValueChoice(request))
                    if requests.len() == 1
                        && answers < 2
                        && request.player == context.controller()
                        && request.domain == ScalarChoiceKind::Boolean =>
                {
                    evaluation.continuation.registers.values[usize::from(request.result)] =
                        Some(EvaluationValue::Bool(true));
                    answers += 1;
                }
                Some(EvaluationRequest::Discard(request))
                    if requests.len() == 1
                        && answers == 2
                        && request.count == 1
                        && request.player == request.chooser =>
                {
                    if player.is_none_or(|player| request.player == player) {
                        evaluation.requests = requests;
                        super::request::validate(engine, &evaluation)?;
                        return Ok(evaluation);
                    }
                    // An earlier opponent's one-card discard has already
                    // completed. No historical hand contents enter this IR.
                }
                Some(
                    EvaluationRequest::PerformBlight(_)
                    | EvaluationRequest::DrawCast(_)
                    | EvaluationRequest::CloakSubset(_)
                    | EvaluationRequest::Populate(_)
                    | EvaluationRequest::Discover(_)
                    | EvaluationRequest::SourceChoice(_)
                    | EvaluationRequest::Discard(_)
                    | EvaluationRequest::ConniveDiscard(_)
                    | EvaluationRequest::CalledCoinSeries(_)
                    | EvaluationRequest::LibraryMillWalk(_)
                    | EvaluationRequest::ObjectCoinFlips(_)
                    | EvaluationRequest::RandomHandLife(_)
                    | EvaluationRequest::EntryDevour(_)
                    | EvaluationRequest::EntryInteger(_)
                    | EvaluationRequest::BasicLandSearch(_)
                    | EvaluationRequest::RegionCardMove(_)
                    | EvaluationRequest::Proliferate(_)
                    | EvaluationRequest::OutsideCard(_)
                    | EvaluationRequest::ManaPayment(_)
                    | EvaluationRequest::CounterPayment(_)
                    | EvaluationRequest::ResourcePayment(_)
                    | EvaluationRequest::Venture(_)
                    | EvaluationRequest::AttackingCopies(_)
                    | EvaluationRequest::ValueChoice(_)
                    | EvaluationRequest::AdjustExistingCounters(_)
                    | EvaluationRequest::Draw(_)
                    | EvaluationRequest::Clash(_)
                    | EvaluationRequest::Vote(_)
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
                    | EvaluationRequest::Damage(_)
                    | EvaluationRequest::CoordinatedLandSelection(_)
                    | EvaluationRequest::LibraryTopChoice(_)
                    | EvaluationRequest::Scry(_),
                )
                | None => return Err(EngineFault::InvalidInFlightCursor),
            }
        }
    }
    Err(EngineFault::InvalidInFlightCursor)
}

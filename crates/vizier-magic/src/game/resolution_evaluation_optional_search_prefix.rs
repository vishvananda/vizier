//! Reconstruct a pure optional search prefix from its authenticated search stage.
#![forbid(clippy::wildcard_enum_match_arm)]
use crate::game::evaluator::EvaluationContinuationExt as _;
use crate::game::{EngineFault, MagicEngine};
use crate::state::{EvaluationRequest, EvaluationValue, ProgramEvaluation};
use vizier_core::{ObjectId, PlayerId};
use vizier_rules::ScalarChoiceKind;

pub(super) fn try_rebuild(
    engine: &MagicEngine,
    object: ObjectId,
    chooser: Option<PlayerId>,
) -> Option<Result<ProgramEvaluation, EngineFault>> {
    let context = super::super::context::Context::load(engine.rules_query(), object).ok()?;
    let program = engine.pack.verified_program(context.program())?.0;
    vizier_content_magic::optional_basic_land_search::tapped(program)?;
    Some(rebuild(engine, object, chooser))
}

fn rebuild(
    engine: &MagicEngine,
    object: ObjectId,
    chooser: Option<PlayerId>,
) -> Result<ProgramEvaluation, EngineFault> {
    let query = engine.rules_query();
    let context = super::super::context::Context::load(query, object)?;
    if chooser != Some(context.controller()) {
        return Err(EngineFault::InvalidInFlightChoices);
    }
    let mut evaluation = context.new_evaluation(query)?;
    let (program, report) = engine
        .pack
        .verified_program(evaluation.program)
        .ok_or(EngineFault::AbilityProgram)?;
    let mut available = report.worst_case_work;
    let mut accepted = false;
    for _ in 0..32 {
        let work = evaluation
            .continuation
            .next_operation_work(engine.pack.ruleset(), program)
            .map_err(|_| EngineFault::ProgramEvaluation)?;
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
        if chunk.effects.is_empty() {
            continue;
        }
        let requests =
            super::super::request::evaluated_requests(&chunk.effects, context.controller())
                .ok_or(EngineFault::InvalidInFlightCursor)?;
        if requests.len() != 1 {
            return Err(EngineFault::InvalidInFlightCursor);
        }
        match requests.front() {
            Some(EvaluationRequest::ValueChoice(request))
                if !accepted
                    && request.player == context.controller()
                    && request.domain == ScalarChoiceKind::Boolean =>
            {
                evaluation.continuation.registers.values[usize::from(request.result)] =
                    Some(EvaluationValue::Bool(true));
                accepted = true;
            }
            Some(EvaluationRequest::BasicLandSearch(request))
                if accepted && request.player == context.controller() =>
            {
                evaluation.requests = requests;
                super::super::request::validate(engine, &evaluation)?;
                return Ok(evaluation);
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
                | EvaluationRequest::Damage(_)
                | EvaluationRequest::CoordinatedLandSelection(_)
                | EvaluationRequest::LibraryTopChoice(_)
                | EvaluationRequest::Scry(_)
                | EvaluationRequest::MiracleReveal { .. },
            )
            | None => {
                return Err(EngineFault::InvalidInFlightCursor);
            }
        }
    }
    Err(EngineFault::InvalidInFlightCursor)
}

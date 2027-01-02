//! One exhaustive request-to-selection boundary shared by recipient roots.
#![forbid(clippy::wildcard_enum_match_arm)]
use crate::game::EngineFault;
use crate::state::{EvaluationRequest, ObjectSelectionInstruction};

pub(in crate::game) fn current(
    request: Option<&EvaluationRequest>,
) -> Result<&ObjectSelectionInstruction, EngineFault> {
    match request {
        Some(EvaluationRequest::ObjectSelection(request)) => Ok(request),
        Some(
            EvaluationRequest::Vote(_)
            | EvaluationRequest::AttackingCopies(_)
            | EvaluationRequest::OutsideCard(_)
            | EvaluationRequest::Clash(_)
            | EvaluationRequest::ManaPayment(_)
            | EvaluationRequest::CounterPayment(_)
            | EvaluationRequest::AdjustExistingCounters(_)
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

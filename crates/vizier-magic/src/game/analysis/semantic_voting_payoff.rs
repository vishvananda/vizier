//! Completed public ballots and the ordered payoff currently awaiting input.
#![forbid(clippy::wildcard_enum_match_arm)]
use super::{Context, SimulationError};
use crate::MagicEngine;
use vizier_core::PlayerId;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum VotingPayoffStage {
    Selection,
    Discard,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SemanticVotingPayoff {
    pub voters: Vec<PlayerId>,
    pub answers: Vec<u16>,
    /// Current participant in the pinned program's payoff iteration.
    pub index: u32,
    pub stage: VotingPayoffStage,
}

pub(super) fn export(
    engine: &MagicEngine,
    context: &Context,
) -> Result<Option<SemanticVotingPayoff>, SimulationError> {
    let Some(cursor) = &engine.in_flight else {
        return Ok(None);
    };
    let Some(evaluation) = &cursor.evaluation else {
        return Ok(None);
    };
    if evaluation.completed_vote.is_none()
        || engine.decision_authority(cursor.decision_player) != Some(context.view.viewer)
    {
        return Ok(None);
    }
    crate::game::resolution_evaluation::voting_payoff::recover(
        engine,
        cursor.subject.object(),
        evaluation,
    )
    .map(Some)
    .map_err(|_| SimulationError::IncompleteKnowledge)
}

pub(super) fn is_evaluated(
    engine: &MagicEngine,
    cursor: &crate::game::in_flight::InFlightAction,
) -> Result<bool, SimulationError> {
    let Some(evaluation) = &cursor.evaluation else {
        return Ok(false);
    };
    if evaluation.completed_vote.is_none() {
        return Ok(false);
    }
    crate::game::resolution_evaluation::voting_payoff::recover(
        engine,
        cursor.subject.object(),
        evaluation,
    )
    .map(|_| true)
    .map_err(|_| SimulationError::IncompleteKnowledge)
}

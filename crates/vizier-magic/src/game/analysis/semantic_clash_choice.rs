//! Public clash progress, without private evaluator registers or command fences.
#![forbid(clippy::wildcard_enum_match_arm)]

use super::{AnalysisHandle, Context, SemanticPendingSubject, SimulationError};
use crate::MagicEngine;
use crate::state::EvaluationRequest;
use vizier_core::PlayerId;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SemanticClashCard {
    pub player: PlayerId,
    pub handle: AnalysisHandle,
    pub bottom: Option<bool>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SemanticPendingClash {
    pub subject: SemanticPendingSubject,
    pub command_player: PlayerId,
    pub decision_player: PlayerId,
    pub controller: PlayerId,
    pub opponent: Option<PlayerId>,
    pub cards: Vec<SemanticClashCard>,
    pub opponents: Vec<PlayerId>,
    /// Present only when the opponent has left the game since the reveal.
    pub controller_won: Option<bool>,
}

pub(super) fn export(
    engine: &MagicEngine,
    context: &Context,
) -> Result<Option<SemanticPendingClash>, SimulationError> {
    let Some(cursor) = &engine.in_flight else {
        return Ok(None);
    };
    let Some(evaluation) = &cursor.evaluation else {
        return Ok(None);
    };
    let Some(EvaluationRequest::Clash(request)) = evaluation.requests.front() else {
        return Ok(None);
    };
    if engine.decision_authority(cursor.decision_player) != Some(context.view.viewer) {
        return Ok(None);
    }
    engine
        .validate_in_flight()
        .map_err(|_| SimulationError::InvalidObservation)?;
    let recovered =
        crate::game::resolution_evaluation::rebuild_clash_prefix(engine, cursor.subject.object())
            .map_err(|_| SimulationError::IncompleteKnowledge)?;
    let Some(EvaluationRequest::Clash(fresh)) = recovered.requests.front() else {
        return Err(SimulationError::InvalidObservation);
    };
    if request.controller != fresh.controller || request.repeat_process != fresh.repeat_process {
        return Err(SimulationError::InvalidObservation);
    }
    let Some(subject) = super::pending_subject(cursor, context)? else {
        return Err(SimulationError::IncompleteKnowledge);
    };
    let mut subject = subject;
    if let SemanticPendingSubject::ResolutionAbility(handle) = subject
        && matches!(
            engine
                .state
                .objects()
                .get(cursor.subject.object())
                .map(|row| &row.role),
            Some(crate::state::ObjectRole::Spell(_))
        )
    {
        subject = SemanticPendingSubject::ResolutionSpell(handle);
    }
    Ok(Some(SemanticPendingClash {
        subject,
        command_player: cursor.meta.player,
        decision_player: cursor.decision_player,
        controller: request.controller,
        opponent: request.opponent,
        opponents: if request.opponent.is_none() {
            crate::game::resolution_evaluation::clash::opponents(engine, request.controller)
        } else {
            Vec::new()
        },
        controller_won: crate::game::resolution_evaluation::clash::fixed_result(engine, evaluation),
        cards: request
            .cards
            .iter()
            .filter(|card| engine.rules_query().player_is_playing(card.player))
            .map(|card| {
                Ok(SemanticClashCard {
                    player: card.player,
                    handle: context.bound_object(card.object)?,
                    bottom: card.bottom,
                })
            })
            .collect::<Result<_, SimulationError>>()?,
    }))
}

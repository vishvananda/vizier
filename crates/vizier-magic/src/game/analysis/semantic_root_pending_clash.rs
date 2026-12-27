//! Authenticate a clash continuation from pinned code and public revealed tops.
#![forbid(clippy::wildcard_enum_match_arm)]

use super::{pending_meta, record_pending_command, restore_subject};
use crate::game::in_flight::{InFlightAction, InFlightStage, InFlightSubject, PlayerChoicePurpose};
use crate::state::{EvaluationRequest, EvaluationValue};
use crate::{
    AnalysisHandle, MagicCommand, MagicEngine, SemanticPendingClash, SemanticReferenceGraph,
    SimulationError,
};
use std::collections::BTreeMap;
use vizier_core::{ObjectId, PlayerId};
use vizier_rules::CLASH_WIN_CAPTURE;

pub(super) fn restore(
    engine: &mut MagicEngine,
    graph: &SemanticReferenceGraph,
    bindings: &BTreeMap<AnalysisHandle, ObjectId>,
    players: &[PlayerId],
    choice: &SemanticPendingClash,
) -> Result<(), SimulationError> {
    use SimulationError::InvalidObservation as Error;
    if !players.contains(&choice.command_player)
        || !players.contains(&choice.decision_player)
        || engine.decision_authority(choice.decision_player) != Some(graph.viewer)
    {
        return Err(Error);
    }
    let subject = restore_subject(engine, graph, bindings, choice.subject)?;
    if !matches!(
        subject,
        InFlightSubject::ResolutionAbility(_) | InFlightSubject::ResolutionSpell(_)
    ) {
        return Err(Error);
    }
    let mut evaluation =
        crate::game::resolution_evaluation::rebuild_clash_prefix(engine, subject.object())
            .map_err(|_| Error)?;
    let Some(EvaluationRequest::Clash(mut request)) = evaluation.requests.pop_front() else {
        return Err(Error);
    };
    if request.controller != choice.controller {
        return Err(Error);
    }
    let opponents =
        crate::game::resolution_evaluation::clash::opponents(engine, request.controller);
    let left = choice
        .opponent
        .is_some_and(|opponent| !engine.rules_query().player_is_playing(opponent));
    if choice.controller_won.is_some() != left {
        return Err(Error);
    }
    let stage = if let Some(opponent) = choice.opponent {
        if !choice.opponents.is_empty()
            || !(left || opponents.contains(&opponent))
            || request.opponent.is_some_and(|fixed| fixed != opponent)
        {
            return Err(Error);
        }
        request.opponent = Some(opponent);
        crate::game::resolution_evaluation::clash::retain_reveal(
            engine,
            &mut request,
            &mut evaluation,
        )
        .map_err(|_| Error)?;
        if let Some(won) = choice.controller_won {
            evaluation
                .continuation
                .state
                .captures
                .insert(CLASH_WIN_CAPTURE, EvaluationValue::Bool(won));
        }
        if request.cards.len() != choice.cards.len() {
            return Err(Error);
        }
        for (card, retained) in request.cards.iter_mut().zip(&choice.cards) {
            if card.player != retained.player
                || bindings.get(&retained.handle) != Some(&card.object)
                || !graph.visible_library.iter().any(|row| {
                    row.handle == retained.handle && row.owner == card.player && row.depth == 0
                })
            {
                return Err(Error);
            }
            card.bottom = retained.bottom;
        }
        let current = request
            .cards
            .iter()
            .find(|card| card.bottom.is_none())
            .ok_or(Error)?;
        if current.player != choice.decision_player {
            return Err(Error);
        }
        InFlightStage::ObjectGroupChoice {
            source: Some(subject.object()),
            kind: crate::ObjectGroupChoiceKind::LibrarySelection,
            minimum: 0,
            maximum: 1,
            ordered: false,
            candidates: vec![current.object],
        }
    } else {
        if choice.opponents != opponents
            || !choice.cards.is_empty()
            || opponents.len() < 2
            || choice.decision_player != request.controller
        {
            return Err(Error);
        }
        InFlightStage::PlayerChoice {
            candidates: opponents,
            purpose: PlayerChoicePurpose::Clash,
        }
    };
    evaluation
        .requests
        .push_front(EvaluationRequest::Clash(request));
    let meta = pending_meta(engine, choice.command_player);
    let mut cursor = InFlightAction::after_boundary(
        &engine.state,
        meta,
        InFlightSubject::ResolutionAbility(subject.object()),
        choice.decision_player,
        stage,
    )
    .map_err(|_| Error)?;
    cursor.evaluation = Some(evaluation);
    cursor.refresh_hash();
    engine.in_flight = Some(cursor);
    engine.validate_in_flight().map_err(|_| Error)?;
    let outcome = crate::game::resolution_evaluation::pending_outcome(
        engine,
        engine.in_flight.as_ref().ok_or(Error)?,
    );
    record_pending_command(engine, meta, MagicCommand::PassPriority, outcome);
    Ok(())
}

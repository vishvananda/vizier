//! Rebuild an outside-game choice from the root's production effect and pool.
#![forbid(clippy::wildcard_enum_match_arm)]

use super::{pending_meta, record_pending};
use crate::AnalysisHandle;
use crate::game::analysis::semantic_references::component_definitions;
use crate::game::in_flight::{InFlightAction, InFlightSubject};
use crate::game::resolution_evaluation;
use crate::{
    MagicEngine, MagicOutcome, PendingComponentDecision, SemanticComponentChoiceOrigin,
    SemanticObjectReference, SemanticPendingComponentChoice, SemanticReferenceGraph,
    SemanticResolvingReference, SimulationError,
};
use std::collections::BTreeMap;
use vizier_core::{ObjectId, PlayerId};

#[path = "semantic_root_pending_learn.rs"]
mod learn;

pub(super) fn restore(
    engine: &mut MagicEngine,
    graph: &SemanticReferenceGraph,
    bindings: &BTreeMap<AnalysisHandle, ObjectId>,
    players: &[PlayerId],
    choice: &SemanticPendingComponentChoice,
) -> Result<(), SimulationError> {
    use SimulationError as Error;
    let (effect_handle, evaluated_draw) = match choice.origin {
        SemanticComponentChoiceOrigin::Learn(subject) => {
            return learn::restore(engine, graph, bindings, players, choice, subject);
        }
        SemanticComponentChoiceOrigin::OutsideGame(effect) => (effect, None),
        SemanticComponentChoiceOrigin::EvaluatedDraw {
            effect,
            object,
            remaining_draws,
        } => {
            if graph.stack.last().map(|row| row.object) != Some(object)
                || graph.resolving
                    != Some(SemanticResolvingReference::Object(
                        SemanticObjectReference::Present(object),
                    ))
            {
                return Err(Error::InvalidObservation);
            }
            let object = *bindings.get(&object).ok_or(Error::InvalidObservation)?;
            (effect, Some((object, remaining_draws)))
        }
    };
    if choice.requires_enclosing_game {
        return Err(Error::UnsupportedProfile);
    }
    if engine.state.active_game_id() != engine.state.root_game
        || !players.contains(&choice.command_player)
        || !players.contains(&choice.decision_player)
        || engine.decision_authority(choice.decision_player) != Some(graph.viewer)
        || choice.candidates.len() < 2
        || choice.candidates.len() > crate::MAX_ENUMERATED_OBJECT_CANDIDATES
        || !choice.candidates.is_sorted()
        || choice.candidates != graph.recipient_outside_game
        || !graph
            .effects
            .iter()
            .any(|effect| effect.id == effect_handle)
    {
        return Err(Error::InvalidObservation);
    }
    let effect = super::super::super::effect_handles(engine)?
        .into_iter()
        .find_map(|(effect, handle)| (handle == effect_handle).then_some(effect))
        .ok_or(Error::InvalidObservation)?;
    let (player, source, candidates) =
        crate::game::outside_game_replacement::current_choice(engine, effect)
            .ok_or(Error::InvalidObservation)?;
    if player != choice.decision_player
        || component_definitions(engine, &candidates)? != choice.candidates
    {
        return Err(Error::InvalidObservation);
    }
    let (subject, evaluation) = match evaluated_draw {
        None => (InFlightSubject::SpecialAction(effect), None),
        Some((object, remaining_draws)) => (
            InFlightSubject::ResolutionAbility(object),
            Some(
                match &graph.bounded_draw_progress {
                    Some(progress) => resolution_evaluation::bounded_draws::rebuild_draw(
                        engine,
                        object,
                        progress,
                        player,
                        Some(remaining_draws),
                    ),
                    None => resolution_evaluation::rebuild_remaining_draws(
                        engine,
                        object,
                        player,
                        remaining_draws,
                    ),
                }
                .map_err(|_| Error::InvalidObservation)?,
            ),
        ),
    };
    let meta = pending_meta(engine, choice.command_player);
    let mut cursor = InFlightAction::for_component_choice(
        &engine.state,
        meta,
        player,
        subject,
        source,
        candidates.clone(),
    )
    .map_err(|_| Error::InvalidObservation)?;
    cursor.evaluation = evaluation;
    cursor.refresh_hash();
    let pending = PendingComponentDecision {
        id: cursor.decision,
        player,
        authority: graph.viewer,
        source,
        expected_revision: cursor.decision_revision,
        candidates,
    };
    if resolution_evaluation::replacement_effect(engine, &cursor) != Some(effect) {
        return Err(Error::InvalidObservation);
    }
    engine.in_flight = Some(cursor);
    engine
        .validate_in_flight()
        .map_err(|_| Error::InvalidObservation)?;
    record_pending(engine, meta, MagicOutcome::SuspendedComponent(pending));
    Ok(())
}

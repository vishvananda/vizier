//! Reach the production block boundary, then restore its validated pile prefix.

use super::{bound_battlefield, pending_meta, record_pending_command};
use crate::game::in_flight::InFlightSubject;
use crate::{
    AnalysisHandle, MagicCommand, MagicEngine, MagicOutcome, SemanticObjectChoiceOrigin,
    SemanticPendingObjectChoice, SemanticPendingSubject, SemanticReferenceGraph, SimulationError,
};
use std::collections::BTreeMap;
use vizier_core::{ObjectId, PlayerId};

pub(super) fn restore(
    engine: &mut MagicEngine,
    graph: &SemanticReferenceGraph,
    bindings: &BTreeMap<AnalysisHandle, ObjectId>,
    players: &[PlayerId],
    choice: &SemanticPendingObjectChoice,
) -> Result<(), SimulationError> {
    use SimulationError as Error;
    let SemanticPendingSubject::SpecialAction(handle) = choice.subject else {
        return Err(Error::InvalidObservation);
    };
    if choice.origin != SemanticObjectChoiceOrigin::Direct
        || !players.contains(&choice.command_player)
        || !players.contains(&choice.decision_player)
        || engine.decision_authority(choice.decision_player) != Some(graph.viewer)
        || !choice.inspected.is_empty()
        || !choice.ordered_inspection.is_empty()
        || choice.candidates.len() > crate::MAX_ENUMERATED_OBJECT_CANDIDATES
        || choice.chosen.len() > crate::MAX_ENUMERATED_OBJECT_POSITIONS
        || !graph.effects.iter().any(|effect| effect.id == handle)
    {
        return Err(Error::InvalidObservation);
    }
    let effect = super::super::super::effect_handles(engine)?
        .into_iter()
        .find_map(|(effect, bound)| (bound == handle).then_some(effect))
        .ok_or(Error::InvalidObservation)?;
    let bind = |handles: &[AnalysisHandle]| {
        handles
            .iter()
            .map(|handle| bound_battlefield(graph, bindings, *handle))
            .collect::<Result<Vec<_>, _>>()
    };
    let candidates = bind(&choice.candidates)?;
    let chosen = bind(&choice.chosen)?;
    if crate::game::random_block_assignment::decision_player(engine, effect)
        != Some(choice.decision_player)
        || crate::game::random_block_assignment::current_candidates(engine, effect, &chosen)
            != Some(candidates.clone())
    {
        return Err(Error::InvalidObservation);
    }
    // Merely having the effect cannot authorize inventing a combat prompt.
    // The current priority state must independently reach this boundary.
    let before = engine.state.clone();
    let meta = pending_meta(engine, choice.command_player);
    let outcome = engine.execute(meta, &MagicCommand::PassPriority);
    if !matches!(outcome, MagicOutcome::SuspendedObjectChoice(_))
        || engine.state != before
        || engine.in_flight.as_ref().map(|cursor| cursor.subject)
            != Some(InFlightSubject::SpecialAction(effect))
    {
        return Err(Error::InvalidObservation);
    }
    if !chosen.is_empty() {
        engine
            .in_flight
            .as_mut()
            .ok_or(Error::InvalidObservation)?
            .continue_special_object_choice(effect, choice.decision_player, candidates, chosen)
            .map_err(|_| Error::InvalidObservation)?;
    }
    engine
        .validate_in_flight()
        .map_err(|_| Error::InvalidObservation)?;
    let pending = engine
        .pending_object_choice_decision()
        .ok_or(Error::InvalidObservation)?;
    record_pending_command(
        engine,
        meta,
        MagicCommand::PassPriority,
        MagicOutcome::SuspendedObjectChoice(pending),
    );
    Ok(())
}

#![forbid(clippy::wildcard_enum_match_arm)]
//! Restore the typed mixed selection without repeating earlier draw/counter effects.
use super::{pending_meta, record_pending_command, restore_subject};
use crate::game::in_flight::InFlightAction;
use crate::{
    AnalysisHandle, MagicCommand, MagicEngine, SemanticPendingProliferate, SemanticReferenceGraph,
    SimulationError,
};
use std::collections::BTreeMap;
use vizier_core::{ObjectId, PlayerId};

pub(super) fn restore(
    engine: &mut MagicEngine,
    graph: &SemanticReferenceGraph,
    bindings: &BTreeMap<AnalysisHandle, ObjectId>,
    players: &[PlayerId],
    choice: &SemanticPendingProliferate,
) -> Result<(), SimulationError> {
    use SimulationError as Error;
    if !players.contains(&choice.command_player)
        || !players.contains(&choice.decision_player)
        || engine.decision_authority(choice.decision_player) != Some(graph.viewer)
        || choice.remaining <= 0
        || choice.completed < 0
        || choice.remaining.checked_add(choice.completed).is_none()
        || choice.objects.len() > crate::MAX_ENUMERATED_OBJECT_CANDIDATES
        || choice.players.len() > players.len()
    {
        return Err(Error::InvalidObservation);
    }
    let subject = restore_subject(engine, graph, bindings, choice.subject)?;
    if !matches!(
        subject,
        crate::game::in_flight::InFlightSubject::ResolutionAbility(_)
            | crate::game::in_flight::InFlightSubject::ResolutionSpell(_)
    ) {
        return Err(Error::InvalidObservation);
    }
    let mut objects: Vec<ObjectId> = choice
        .objects
        .iter()
        .map(|id| bindings.get(id).copied().ok_or(Error::InvalidObservation))
        .collect::<Result<_, _>>()?;
    objects.sort_unstable();
    let evaluation = crate::game::resolution_evaluation::rebuild_proliferate_at_mode(
        engine,
        subject.object(),
        choice.decision_player,
        choice.remaining,
        choice.completed,
        choice.mode_position,
    )
    .map_err(|_| Error::InvalidObservation)?;
    let meta = pending_meta(engine, choice.command_player);
    let mut cursor = InFlightAction::for_resolution_proliferate(
        &engine.state,
        meta,
        crate::game::in_flight::InFlightSubject::ResolutionAbility(subject.object()),
        choice.decision_player,
        objects,
        choice.players.clone(),
    )
    .map_err(|_| Error::InvalidObservation)?;
    cursor.evaluation = Some(evaluation);
    cursor.refresh_hash();
    engine.in_flight = Some(cursor);
    engine
        .validate_in_flight()
        .map_err(|_| Error::InvalidObservation)?;
    let outcome = crate::game::resolution_evaluation::pending_outcome(
        engine,
        engine.in_flight.as_ref().ok_or(Error::InvalidObservation)?,
    );
    record_pending_command(engine, meta, MagicCommand::PassPriority, outcome);
    Ok(())
}

//! Rebuild a public pile decision from the pinned program and revealed positions.
#![forbid(clippy::wildcard_enum_match_arm)]

use super::{pending_meta, record_pending_command, restore_subject};
use crate::game::in_flight::{InFlightAction, InFlightSubject};
use crate::game::resolution_evaluation::{
    public_library_piles, rebuild_public_library_piles_prefix,
};
use crate::state::{EvaluationRequest, PublicLibraryPilePhase};
use crate::{
    AnalysisHandle, MagicCommand, MagicEngine, SemanticPendingPublicLibraryPiles,
    SemanticReferenceGraph, SimulationError,
};
use std::collections::BTreeMap;
use vizier_core::{ObjectId, PlayerId};

pub(super) fn restore(
    engine: &mut MagicEngine,
    graph: &SemanticReferenceGraph,
    bindings: &BTreeMap<AnalysisHandle, ObjectId>,
    players: &[PlayerId],
    choice: &SemanticPendingPublicLibraryPiles,
) -> Result<(), SimulationError> {
    use SimulationError::InvalidObservation as Error;
    if !players.contains(&choice.command_player)
        || !players.contains(&choice.decision_player)
        || engine.decision_authority(choice.decision_player) != Some(graph.viewer)
        || choice.phase == PublicLibraryPilePhase::Reveal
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
        rebuild_public_library_piles_prefix(engine, subject.object()).map_err(|_| Error)?;
    let Some(EvaluationRequest::PublicLibraryPiles(request)) = evaluation.requests.front_mut()
    else {
        return Err(Error);
    };
    if request.controller != choice.controller
        || request.opponent_separates != choice.opponent_separates
        || choice.window.len() > usize::from(request.count)
    {
        return Err(Error);
    }
    for (depth, handle) in choice.window.iter().enumerate() {
        let object = bindings.get(handle).copied().ok_or(Error)?;
        if !graph.visible_library.iter().any(|row| {
            row.handle == *handle
                && row.owner == choice.controller
                && usize::try_from(row.depth) == Ok(depth)
        }) {
            return Err(Error);
        }
        request.window.push(object);
    }
    request.phase = choice.phase;
    let (decision_player, stage) =
        public_library_piles::offer(engine, subject.object(), request).ok_or(Error)?;
    if decision_player != choice.decision_player {
        return Err(Error);
    }
    let meta = pending_meta(engine, choice.command_player);
    let mut cursor = InFlightAction::after_boundary(
        &engine.state,
        meta,
        InFlightSubject::ResolutionAbility(subject.object()),
        decision_player,
        stage,
    )
    .map_err(|_| Error)?;
    cursor.evaluation = Some(evaluation);
    cursor.refresh_hash();
    engine.in_flight = Some(cursor);
    engine.validate_in_flight().map_err(|_| Error)?;
    let cursor = engine.in_flight.as_ref().ok_or(Error)?;
    let outcome = crate::game::resolution_evaluation::pending_outcome(engine, cursor);
    record_pending_command(engine, meta, MagicCommand::PassPriority, outcome);
    Ok(())
}

//! Restore an evaluated draw using its public remaining occurrence count.
#![forbid(clippy::wildcard_enum_match_arm)]
use crate::game::in_flight::{InFlightAction, InFlightSubject, RuleReplacementProposal};
use crate::{
    AnalysisHandle, MagicCommandMeta, MagicEngine, MagicOutcome, SemanticPendingDrawReplacement,
    SemanticReferenceGraph, SimulationError,
};
use std::collections::BTreeMap;
use vizier_core::ObjectId;

pub(super) fn bound_source(
    graph: &SemanticReferenceGraph,
    bindings: &BTreeMap<AnalysisHandle, ObjectId>,
    handle: AnalysisHandle,
) -> Result<ObjectId, SimulationError> {
    if !graph.battlefield.iter().any(|row| row.handle == handle)
        && !graph
            .zones
            .iter()
            .any(|zone| zone.cards.iter().any(|row| row.handle == handle))
    {
        return Err(SimulationError::InvalidObservation);
    }
    bindings
        .get(&handle)
        .copied()
        .ok_or(SimulationError::InvalidObservation)
}

pub(super) fn restore(
    engine: &mut MagicEngine,
    graph: &SemanticReferenceGraph,
    bindings: &BTreeMap<AnalysisHandle, ObjectId>,
    choice: &SemanticPendingDrawReplacement,
    meta: MagicCommandMeta,
) -> Result<MagicOutcome, SimulationError> {
    use SimulationError as Error;
    let remaining = choice
        .remaining_draws
        .filter(|n| *n > 0)
        .ok_or(Error::InvalidObservation)?;
    let handle = choice.stack_object.ok_or(Error::InvalidObservation)?;
    if graph.stack.last().map(|row| row.object) != Some(handle)
        || choice.occurrence != 0
        || !choice.prior.is_empty()
    {
        return Err(Error::InvalidObservation);
    }
    let object = *bindings.get(&handle).ok_or(Error::InvalidObservation)?;
    let evaluation = match &graph.bounded_draw_progress {
        Some(progress) => crate::game::resolution_evaluation::bounded_draws::rebuild_draw(
            engine,
            object,
            progress,
            choice.draw_player,
            Some(remaining),
        ),
        None => crate::game::resolution_evaluation::rebuild_remaining_draws(
            engine,
            object,
            choice.draw_player,
            remaining,
        ),
    }
    .map_err(|_| Error::InvalidObservation)?;
    let proposal = RuleReplacementProposal::Draw {
        player: choice.draw_player,
        occurrence: 0,
    };
    let (_, options) = crate::game::skip_replacement::current_draw_choice(engine, &proposal, &[])
        .ok_or(Error::InvalidObservation)?;
    let mut cursor = InFlightAction::for_replacement_choice(
        &engine.state,
        meta,
        choice.decision_player,
        InFlightSubject::ResolutionAbility(object),
        proposal,
        options,
    )
    .map_err(|_| Error::InvalidObservation)?;
    cursor.evaluation = Some(evaluation);
    cursor.refresh_hash();
    engine.in_flight = Some(cursor);
    engine
        .validate_in_flight()
        .map_err(|_| Error::InvalidObservation)?;
    engine
        .pending_replacement_decision()
        .map(MagicOutcome::SuspendedReplacement)
        .ok_or(Error::InvalidObservation)
}

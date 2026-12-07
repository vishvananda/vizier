//! Restore a mandatory payoff group without reapplying preceding payoffs.
#![forbid(clippy::wildcard_enum_match_arm)]
use super::{pending_meta, record_pending_command};
use crate::game::in_flight::{InFlightAction, InFlightSubject};
use crate::{
    AnalysisHandle, MagicCommand, MagicEngine, SemanticPendingObjectGroup, SemanticReferenceGraph,
    SimulationError,
};
use std::collections::BTreeMap;
use vizier_core::ObjectId;

pub(super) fn restore(
    engine: &mut MagicEngine,
    graph: &SemanticReferenceGraph,
    bindings: &BTreeMap<AnalysisHandle, ObjectId>,
    choice: &SemanticPendingObjectGroup,
    subject: InFlightSubject,
) -> Result<bool, SimulationError> {
    let Some(progress) = &graph.voting_payoff else {
        return Ok(false);
    };
    let error = SimulationError::InvalidObservation;
    if progress.stage != crate::VotingPayoffStage::Selection
        || !choice.prior.is_empty()
        || !choice.prior_placements.is_empty()
        || !choice.inspected.is_empty()
        || choice.mode_position.is_some()
        || choice.resource_payment.is_some()
        || choice.combat_declaration.is_some()
    {
        return Err(error);
    }
    let evaluation = crate::game::resolution_evaluation::voting_payoff::rebuild(
        engine,
        subject.object(),
        progress,
    )
    .map_err(|_| error)?;
    let request =
        crate::game::resolution_evaluation::object_selection::current(evaluation.requests.front())
            .map_err(|_| error)?;
    let expected = crate::game::resolution_evaluation::object_selection::choice(
        engine,
        subject.object(),
        request,
    )
    .map_err(|_| error)?;
    let candidates = choice
        .candidates
        .iter()
        .map(|handle| bindings.get(handle).copied().ok_or(error))
        .collect::<Result<Vec<_>, _>>()?;
    let mut actual = expected.clone();
    actual.candidates = candidates;
    if actual != expected
        || request.player != choice.decision_player
        || choice.source.and_then(|h| bindings.get(&h)).copied() != expected.source
        || choice.kind != expected.kind
        || choice.minimum != expected.minimum
        || choice.maximum != expected.maximum
        || choice.ordered != expected.ordered
    {
        return Err(error);
    }
    let meta = pending_meta(engine, choice.command_player);
    let mut cursor = InFlightAction::for_object_group_choice(
        &engine.state,
        meta,
        choice.decision_player,
        InFlightSubject::ResolutionAbility(subject.object()),
        expected,
    )
    .map_err(|_| error)?;
    cursor.evaluation = Some(evaluation);
    cursor.refresh_hash();
    engine.in_flight = Some(cursor);
    engine.validate_in_flight().map_err(|_| error)?;
    let outcome = crate::game::resolution_evaluation::pending_outcome(
        engine,
        engine.in_flight.as_ref().ok_or(error)?,
    );
    record_pending_command(engine, meta, MagicCommand::PassPriority, outcome);
    Ok(true)
}

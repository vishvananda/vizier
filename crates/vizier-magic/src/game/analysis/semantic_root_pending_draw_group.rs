//! Rederive the inspected top-card choice from its production replacement.

use super::{pending_meta, record_pending, restore_subject};
use crate::game::in_flight::{InFlightAction, InFlightStage, InFlightSubject};
use crate::{
    AnalysisHandle, MagicCommand, MagicEngine, MagicOutcome, ObjectGroupChoiceKind,
    ObjectGroupChoiceSpec, SemanticPendingObjectGroup, SemanticPendingSubject,
    SemanticReferenceGraph, SimulationError,
};
use std::collections::BTreeMap;
use vizier_core::ObjectId;

pub(super) fn restore(
    engine: &mut MagicEngine,
    graph: &SemanticReferenceGraph,
    bindings: &BTreeMap<AnalysisHandle, ObjectId>,
    choice: &SemanticPendingObjectGroup,
) -> Result<bool, SimulationError> {
    use SimulationError as Error;
    if choice.kind != ObjectGroupChoiceKind::LibrarySelection || choice.source.is_some() {
        return Ok(false);
    }
    let (subject, evaluation) = match choice.subject {
        SemanticPendingSubject::SpecialAction(handle) => {
            let effect = super::super::super::effect_handles(engine)?
                .into_iter()
                .find_map(|(effect, bound)| (bound == handle).then_some(effect))
                .ok_or(Error::InvalidObservation)?;
            // The native boundary must independently reach this exact effect
            // without applying speculative replacement mutations. An active
            // effect alone cannot authorize an invented draw continuation.
            let before = engine.state.clone();
            let meta = pending_meta(engine, choice.command_player);
            let outcome = engine.execute(meta, &MagicCommand::PassPriority);
            if !matches!(outcome, MagicOutcome::SuspendedObjectGroup(_))
                || engine.state != before
                || engine.in_flight.as_ref().map(|cursor| cursor.subject)
                    != Some(InFlightSubject::SpecialAction(effect))
            {
                return Err(Error::InvalidObservation);
            }
            (InFlightSubject::SpecialAction(effect), None)
        }
        SemanticPendingSubject::ResolutionSpell(_)
        | SemanticPendingSubject::ResolutionAbility(_) => {
            let subject = restore_subject(engine, graph, bindings, choice.subject)?;
            let evaluation = match &graph.bounded_draw_progress {
                Some(progress) => crate::game::resolution_evaluation::bounded_draws::rebuild_draw(
                    engine,
                    subject.object(),
                    progress,
                    choice.decision_player,
                    None,
                ),
                None => crate::game::resolution_evaluation::rebuild_draw_prefix(
                    engine,
                    subject.object(),
                    choice.decision_player,
                ),
            };
            let Ok(evaluation) = evaluation else {
                return Ok(false);
            };
            (
                InFlightSubject::ResolutionAbility(subject.object()),
                Some(evaluation),
            )
        }
        SemanticPendingSubject::Cast(_)
        | SemanticPendingSubject::CastBack(_)
        | SemanticPendingSubject::CastFace { .. }
        | SemanticPendingSubject::RetainedResolutionAbility(_)
        | SemanticPendingSubject::ActivatedAbility { .. }
        | SemanticPendingSubject::ReturnEntry(_)
        | SemanticPendingSubject::TurnBoundary
        | SemanticPendingSubject::CombatDeclaration => return Ok(false),
    };
    if !choice.prior.is_empty()
        || !choice.inspected.is_empty()
        || choice.source.is_some()
        || choice.combat_declaration.is_some()
        || choice.candidates.len() < 2
        || choice.candidates.len() > crate::MAX_ENUMERATED_OBJECT_CANDIDATES
    {
        return Err(Error::InvalidObservation);
    }
    let candidates = choice
        .candidates
        .iter()
        .map(|handle| {
            if !graph
                .visible_library
                .iter()
                .any(|row| row.handle == *handle && row.owner == choice.decision_player)
            {
                return Err(Error::InvalidObservation);
            }
            bindings
                .get(handle)
                .copied()
                .ok_or(Error::InvalidObservation)
        })
        .collect::<Result<Vec<_>, _>>()?;
    let meta = pending_meta(engine, choice.command_player);
    let mut cursor = InFlightAction::for_object_group_choice(
        &engine.state,
        meta,
        choice.decision_player,
        subject,
        ObjectGroupChoiceSpec {
            source: None,
            kind: choice.kind,
            minimum: choice.minimum,
            maximum: choice.maximum,
            ordered: choice.ordered,
            candidates,
        },
    )
    .map_err(|_| Error::InvalidObservation)?;
    cursor.evaluation = evaluation;
    cursor.refresh_hash();
    engine.in_flight = Some(cursor);
    let effect = crate::game::resolution_evaluation::replacement_effect(
        engine,
        engine.in_flight.as_ref().ok_or(Error::InvalidObservation)?,
    )
    .ok_or(Error::InvalidObservation)?;
    let (player, expected) =
        crate::game::draw_selection_replacement::current_choice(engine, effect)
            .ok_or(Error::InvalidObservation)?;
    let cursor = engine.in_flight.as_ref().ok_or(Error::InvalidObservation)?;
    if player != choice.decision_player
        || cursor.stage
            != (InFlightStage::ObjectGroupChoice {
                source: expected.source,
                kind: expected.kind,
                minimum: expected.minimum,
                maximum: expected.maximum,
                ordered: expected.ordered,
                candidates: expected.candidates,
            })
    {
        return Err(Error::InvalidObservation);
    }
    engine
        .validate_in_flight()
        .map_err(|_| Error::InvalidObservation)?;
    let pending = engine
        .pending_object_group_decision()
        .ok_or(Error::InvalidObservation)?;
    record_pending(engine, meta, MagicOutcome::SuspendedObjectGroup(pending));
    Ok(true)
}

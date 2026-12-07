//! Preserve a committed random reveal while rebuilding its typed life choice.

use super::{pending_meta, record_pending_command, restore_subject};
use crate::game::in_flight::{InFlightAction, InFlightStage};
use crate::game::semantic_setup::SemanticSetup;
use crate::state::{ObjectReference, ProgramEvaluation, RulesSource, ZoneKind};
use crate::{
    AnalysisHandle, MagicCommand, MagicEngine, SemanticObjectChoiceOrigin,
    SemanticPendingObjectChoice, SemanticReferenceGraph, SimulationError,
};
use std::collections::BTreeMap;
use vizier_core::{ObjectId, PlayerId};

fn checked_choice(
    engine: &MagicEngine,
    graph: &SemanticReferenceGraph,
    bindings: &BTreeMap<AnalysisHandle, ObjectId>,
    players: &[PlayerId],
    choice: &SemanticPendingObjectChoice,
) -> Result<(ObjectId, ObjectId, ProgramEvaluation), SimulationError> {
    use SimulationError as Error;
    if choice.origin != SemanticObjectChoiceOrigin::EvaluatedRandomHandLife
        || !players.contains(&choice.command_player)
        || !players.contains(&choice.decision_player)
        || engine.decision_authority(choice.decision_player) != Some(graph.viewer)
        || !choice.inspected.is_empty()
        || !choice.ordered_inspection.is_empty()
    {
        return Err(Error::InvalidObservation);
    }
    let subject = restore_subject(engine, graph, bindings, choice.subject)?;
    let ([candidate], [card]) = (choice.candidates.as_slice(), choice.chosen.as_slice()) else {
        return Err(Error::InvalidObservation);
    };
    let object = subject.object();
    if bindings.get(candidate) != Some(&object)
        || (!graph.recipient_hand.iter().any(|row| row.handle == *card)
            && !graph
                .visible_other_hands
                .iter()
                .any(|row| row.handle == *card && row.owner == choice.decision_player))
    {
        return Err(Error::InvalidObservation);
    }
    let card = *bindings.get(card).ok_or(Error::InvalidObservation)?;
    if engine.state.objects().get(card).is_none_or(|row| {
        row.location != engine.location(ZoneKind::Hand, Some(choice.decision_player))
    }) {
        return Err(Error::InvalidObservation);
    }
    let evaluation = crate::game::resolution_evaluation::rebuild_random_hand_life_prefix(
        engine,
        object,
        choice.decision_player,
    )
    .map_err(|_| Error::InvalidObservation)?;
    Ok((object, card, evaluation))
}

/// The current typed origin retains the card revealed to all seats.
/// Recreate that public knowledge through the production grant owner before
/// sealing the root's initial state, without consuming its random stream.
pub(super) fn install_reveal(
    setup: &mut SemanticSetup,
    graph: &SemanticReferenceGraph,
    bindings: &BTreeMap<AnalysisHandle, ObjectId>,
) -> Result<(), SimulationError> {
    let Some(choice) = graph
        .pending_object_choice
        .as_ref()
        .filter(|choice| choice.origin == SemanticObjectChoiceOrigin::EvaluatedRandomHandLife)
    else {
        return Ok(());
    };
    let engine = setup.engine();
    let players = graph.players.iter().map(|row| row.id).collect::<Vec<_>>();
    let (object, card, _) = checked_choice(engine, graph, bindings, &players, choice)?;
    let events = crate::game::knowledge::objects_mutations(
        engine.rules_query(),
        &RulesSource::Object(ObjectReference::Live(object)),
        &engine.participating_players(),
        &[card],
    )
    .map_err(|_| SimulationError::InvalidObservation)?;
    setup
        .stage(events)
        .map_err(|_| SimulationError::InvalidObservation)
}

pub(super) fn restore(
    engine: &mut MagicEngine,
    graph: &SemanticReferenceGraph,
    bindings: &BTreeMap<AnalysisHandle, ObjectId>,
    players: &[PlayerId],
    choice: &SemanticPendingObjectChoice,
) -> Result<(), SimulationError> {
    use SimulationError as Error;
    let (object, card, evaluation) = checked_choice(engine, graph, bindings, players, choice)?;
    let meta = pending_meta(engine, choice.command_player);
    let mut cursor = InFlightAction::for_resolution_object_choice(
        &engine.state,
        meta,
        object,
        choice.decision_player,
        vec![object],
    )
    .map_err(|_| Error::InvalidObservation)?;
    cursor.stage = InFlightStage::ObjectChoice {
        candidates: vec![object],
        chosen: vec![card],
    };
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

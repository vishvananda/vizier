//! Rebuild a choice from outside the game from verified IR; never copy a host
//! evaluation into the root.
#![forbid(clippy::wildcard_enum_match_arm)]
use super::super::{pending_meta, record_pending_command};
use crate::game::analysis::semantic_references::component_definitions;
use crate::game::in_flight::{InFlightAction, InFlightSubject};
use crate::{
    AnalysisHandle, MagicCommand, MagicEngine, SemanticPendingComponentChoice,
    SemanticReferenceGraph, SemanticValueChoiceSubject, SimulationError,
};
use std::collections::BTreeMap;
use vizier_core::{ObjectId, PlayerId};

pub(super) fn restore(
    engine: &mut MagicEngine,
    graph: &SemanticReferenceGraph,
    bindings: &BTreeMap<AnalysisHandle, ObjectId>,
    players: &[PlayerId],
    choice: &SemanticPendingComponentChoice,
    subject: SemanticValueChoiceSubject,
) -> Result<(), SimulationError> {
    use SimulationError::InvalidObservation as invalid;
    if choice.requires_enclosing_game
        || !players.contains(&choice.command_player)
        || !players.contains(&choice.decision_player)
        || engine.decision_authority(choice.decision_player) != Some(graph.viewer)
        || choice.candidates.is_empty()
        || !choice.candidates.is_sorted()
    {
        return Err(invalid);
    }
    let (handle, spell) = match subject {
        SemanticValueChoiceSubject::Spell(handle) => (handle, true),
        SemanticValueChoiceSubject::Ability(handle) => (handle, false),
    };
    if !graph
        .stack
        .iter()
        .any(|row| row.object == handle && row.spell.is_some() == spell)
    {
        return Err(invalid);
    }
    let object = *bindings.get(&handle).ok_or(invalid)?;
    let evaluation = crate::game::resolution_evaluation::outside_card::rebuild(
        engine,
        object,
        choice.decision_player,
    )
    .map_err(|_| invalid)?;
    let candidates = crate::game::resolution_evaluation::outside_card::request(&evaluation)
        .map_err(|_| invalid)?
        .candidates
        .clone();
    if component_definitions(engine, &candidates)? != choice.candidates {
        return Err(invalid);
    }
    let meta = pending_meta(engine, choice.command_player);
    // Evaluated spell and ability choices both use ResolutionAbility internally.
    let mut cursor = InFlightAction::for_component_choice(
        &engine.state,
        meta,
        choice.decision_player,
        InFlightSubject::ResolutionAbility(object),
        Some(object),
        candidates,
    )
    .map_err(|_| invalid)?;
    cursor.evaluation = Some(evaluation);
    cursor.refresh_hash();
    engine.in_flight = Some(cursor);
    engine.validate_in_flight().map_err(|_| invalid)?;
    let outcome = crate::game::resolution_evaluation::pending_outcome(
        engine,
        engine.in_flight.as_ref().ok_or(invalid)?,
    );
    record_pending_command(engine, meta, MagicCommand::PassPriority, outcome);
    Ok(())
}

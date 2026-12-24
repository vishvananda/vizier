//! Restore a production-derived placement without recommitting its draw/discard.
#![forbid(clippy::wildcard_enum_match_arm)]

use super::super::{pending_meta, record_pending_command, restore_subject};
use crate::game::in_flight::{InFlightAction, InFlightSubject};
use crate::{
    AnalysisHandle, MagicCommand, MagicEngine, SemanticPendingDiscardPlacement,
    SemanticReferenceGraph, SimulationError,
};
use std::collections::BTreeMap;
use vizier_core::{ObjectId, PlayerId};

/// Restore the current public knowledge of the revealed hand, including for
/// recipients other than the discard owner. This does not replay the reveal
/// instruction or mutate any card. The exact resolved mode and still-pending
/// chosen card are proven before any knowledge is installed.
pub(in crate::game::analysis) fn install_revealed_hand(
    setup: &mut crate::game::semantic_setup::SemanticSetup,
    graph: &SemanticReferenceGraph,
    bindings: &BTreeMap<AnalysisHandle, ObjectId>,
) -> Result<(), SimulationError> {
    use crate::state::{ObjectReference, RulesSource, ZoneKind};
    use SimulationError as Error;

    // A spell that has not started to resolve has shown no card yet.
    let Some(choice) = graph.pending_discard_placement.as_ref().filter(|choice| {
        choice.origin == crate::SemanticDiscardPlacementOrigin::EvaluatedDiscard
            && graph.resolving.is_some()
    }) else {
        return Ok(());
    };
    let crate::SemanticPendingSubject::ResolutionSpell(handle) = choice.subject else {
        return Ok(());
    };
    let object = *bindings.get(&handle).ok_or(Error::InvalidObservation)?;
    let engine = setup.engine();
    let cards = choice
        .cards
        .iter()
        .map(|handle| {
            bindings
                .get(handle)
                .copied()
                .ok_or(Error::InvalidObservation)
        })
        .collect::<Result<Vec<_>, _>>()?;
    // A generic program shows the hand in an earlier instruction. The older
    // discard request reveals it with the choice.
    let held = crate::game::resolution_evaluation::held_discard_revealed(engine, object, &cards);
    let player = match held {
        Some(false) => return Ok(()),
        Some(true) => choice.decision_player,
        None => {
            let Some(request) =
                crate::game::resolution_evaluation::rebuild_revealed_hand_request(engine, object)
                    .map_err(|_| Error::InvalidObservation)?
            else {
                return Ok(());
            };
            if request.player != choice.decision_player || cards.len() != 1 {
                return Err(Error::InvalidObservation);
            }
            request.player
        }
    };
    if engine.decision_authority(choice.decision_player) != Some(graph.viewer) {
        return Err(Error::InvalidObservation);
    }
    crate::game::resolution_evaluation::rebuild_discard_placement_prefix(
        engine,
        object,
        choice.decision_player,
        &cards,
        choice.origin,
    )
    .map_err(|_| Error::InvalidObservation)?;
    let player_hand = engine.location(ZoneKind::Hand, Some(player));
    let players = engine
        .active_game()
        .players
        .keys()
        .copied()
        .collect::<Vec<_>>();
    let events = crate::game::knowledge::objects_mutations(
        engine.rules_query(),
        &RulesSource::Object(ObjectReference::Live(object)),
        &players,
        engine.objects_in(player_hand),
    )
    .map_err(|_| Error::InvalidObservation)?;
    setup.stage(events).map_err(|_| Error::InvalidObservation)
}

pub(super) fn restore(
    engine: &mut MagicEngine,
    graph: &SemanticReferenceGraph,
    bindings: &BTreeMap<AnalysisHandle, ObjectId>,
    players: &[PlayerId],
    choice: &SemanticPendingDiscardPlacement,
) -> Result<(), SimulationError> {
    use SimulationError as Error;
    if !players.contains(&choice.command_player)
        || !players.contains(&choice.decision_player)
        || engine.decision_authority(choice.decision_player) != Some(graph.viewer)
        || choice.random_count != 0
        || !choice.prior.is_empty()
        || !choice.prior_placements.is_empty()
        || engine.in_flight.is_some()
    {
        return Err(Error::InvalidObservation);
    }
    let subject = restore_subject(engine, graph, bindings, choice.subject)?;
    let cards = choice
        .cards
        .iter()
        .map(|handle| {
            if !graph.recipient_hand.iter().any(|row| row.handle == *handle)
                && !graph
                    .visible_other_hands
                    .iter()
                    .any(|row| row.handle == *handle)
            {
                return Err(Error::InvalidObservation);
            }
            bindings
                .get(handle)
                .copied()
                .ok_or(Error::InvalidObservation)
        })
        .collect::<Result<Vec<_>, _>>()?;
    let source = bindings
        .get(&choice.source)
        .copied()
        .ok_or(Error::InvalidObservation)?;
    if !graph
        .battlefield
        .iter()
        .any(|row| row.handle == choice.source)
        || crate::game::discard_replacement::discard_source(
            engine.rules_query(),
            choice.decision_player,
        )
        .ok()
        .flatten()
            != Some(source)
    {
        return Err(Error::InvalidObservation);
    }
    let evaluation = crate::game::resolution_evaluation::rebuild_discard_placement_prefix(
        engine,
        subject.object(),
        choice.decision_player,
        &cards,
        choice.origin,
    )
    .map_err(|_| Error::InvalidObservation)?;
    let meta = pending_meta(engine, choice.command_player);
    let mut cursor = InFlightAction::for_discard_placement_choice(
        &engine.state,
        meta,
        choice.decision_player,
        match subject {
            InFlightSubject::ResolutionAbility(object) => {
                InFlightSubject::ResolutionAbility(object)
            }
            InFlightSubject::ResolutionSpell(object) => InFlightSubject::ResolutionSpell(object),
            InFlightSubject::Cast(_)
            | InFlightSubject::CastBack(_)
            | InFlightSubject::PlayLand(_)
            | InFlightSubject::ActivatedAbility(_)
            | InFlightSubject::SpecialAction(_)
            | InFlightSubject::TurnUntap(_)
            | InFlightSubject::CombatDamage
            | InFlightSubject::CombatDamageAssignment
            | InFlightSubject::CombatDeclaration
            | InFlightSubject::ReturnEntry(_)
            | InFlightSubject::TurnBoundary
            | InFlightSubject::TriggerPlacement(_)
            | InFlightSubject::OpeningHand => return Err(Error::InvalidObservation),
        },
        Some(source),
        cards,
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

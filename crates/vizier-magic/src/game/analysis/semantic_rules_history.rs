//! The rules history as a recipient knows it: the facts of the turn so far
//! and of the game in the graph's flow, each naming what the graph can: an
//! object in a public place, a card in the recipient's bound hand, or a
//! snapshot. An opponent's hand and either library are sampled by the root;
//! references to their cards are forgotten where the fact permits it.

#![forbid(clippy::wildcard_enum_match_arm)]

use super::SemanticEffectBinder;
use crate::state::{HistoryFact, HistoryFactKind, HistorySpan, MagicEventKind, ObjectReference};
use crate::{MagicEngine, SemanticObjectReference, SemanticTurn, SimulationError};
use std::cell::Cell;
use std::collections::BTreeMap;
use vizier_core::{ObjectId, PlayerId};

/// A fact of the rules history in a recipient's graph.
pub type SemanticHistoryFact = HistoryFact<SemanticObjectReference, SemanticTurn, ()>;

pub(super) fn export(
    closure: &mut super::Closure<'_>,
    history: &mut super::super::semantic_history::History,
) -> Result<Vec<SemanticHistoryFact>, SimulationError> {
    let engine = closure.engine;
    let flow = engine.active_flow_id();
    let turn = engine.active_flow().turn.turn;
    let viewer = closure.context.view.viewer;
    let disclosure =
        crate::game::recipient_history_source::GraphHistoryDisclosure::new(engine, viewer);
    let mut exported = Vec::new();
    for fact in engine
        .state
        .active_instance()
        .rules_history
        .facts
        .iter()
        .filter(|fact| fact.flow == flow && (fact.span == HistorySpan::Game || fact.turn == turn))
    {
        let error = Cell::new(None);
        let known = fact.map_known(
            |reference| {
                if !disclosure.visible(engine, reference) {
                    return None;
                }
                match closure.reference(reference) {
                    Ok(bound) => Some(bound),
                    Err(SimulationError::IncompleteKnowledge)
                        if matches!(reference, ObjectReference::LastKnown(_)) =>
                    {
                        None
                    }
                    Err(failure) => {
                        error.set(Some(failure));
                        None
                    }
                }
            },
            |turn| match history.turn(*turn) {
                Ok(bound) => Some(bound),
                Err(failure) => {
                    error.set(Some(failure));
                    None
                }
            },
            |_| Some(()),
        );
        if let Some(failure) = error.get() {
            return Err(failure);
        }
        if let Some(known) = known {
            exported.push(known);
        }
    }
    Ok(exported)
}

/// The history change that installs `facts` in the engine's active flow.
///
/// # Errors
/// Rejects a reference or turn with no local binding.
pub fn reconstruct(
    engine: &MagicEngine,
    facts: &[SemanticHistoryFact],
    drawn_hand: &BTreeMap<(PlayerId, u32), ObjectId>,
    binder: &mut impl SemanticEffectBinder,
) -> Result<Option<MagicEventKind>, SimulationError> {
    let flow = engine.active_flow_id();
    let before = engine.state.active_instance().rules_history.clone();
    let mut after = before.clone();
    for fact in facts {
        let turn = binder.turn(fact.turn)?;
        let mut mapped = fact.try_map(
            |reference| binder.object(reference),
            |_| Ok(turn),
            |()| Ok(flow),
        )?;
        if let HistoryFactKind::PermanentAcquired {
            permanent,
            controller,
        } = &mapped.kind
            && (mapped.turn != engine.active_flow().turn.turn
                || mapped.span != HistorySpan::Turn
                || !engine.card_pack().tracks_control_acquisition()
                || !crate::state::valid_control_acquisition(
                    &engine.state,
                    engine.state.active_instance(),
                    permanent,
                    *controller,
                ))
        {
            return Err(SimulationError::InvalidObservation);
        }
        if let HistoryFactKind::Died { creature, arrivals } = &mapped.kind
            && !crate::state::valid_death_receipt(
                &engine.state,
                engine.state.active_instance(),
                creature,
                arrivals,
            )
        {
            return Err(SimulationError::InvalidObservation);
        }
        if let HistoryFactKind::Drew {
            player,
            card,
            ordinal,
        } = &mut mapped.kind
            && card.is_none()
            && let Some(object) = drawn_hand.get(&(*player, *ordinal))
        {
            *card = Some(ObjectReference::Live(*object));
        }
        after.record(mapped);
    }
    Ok(
        (after != before).then(|| MagicEventKind::RulesHistoryChanged {
            game: engine.state.active_game_id(),
            before,
            after,
        }),
    )
}

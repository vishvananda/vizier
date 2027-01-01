//! The rules history as a recipient knows it: the facts of the turn so far
//! and of the game in the graph's flow, each naming what the graph can: an
//! object in a public place, a card in the recipient's bound hand, or a
//! snapshot. An opponent's hand and either library are sampled by the root;
//! references to their cards are forgotten where the fact permits it.

#![forbid(clippy::wildcard_enum_match_arm)]

use super::SemanticEffectBinder;
use crate::state::{
    Happening, HistoryFact, HistoryFactKind, HistoryMove, HistorySpan, LastKnownId, MagicEventKind,
    ObjectReference, PlayerTally,
};
use crate::{MagicEngine, SemanticObjectReference, SemanticTurn, SimulationError};
use std::cell::Cell;
use std::collections::BTreeMap;
use vizier_core::{ObjectId, PlayerId};
use vizier_rules::HistoryZone;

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
    let named = named_objects(closure);
    let mut exported = Vec::new();
    let mut facts = engine
        .state
        .active_instance()
        .rules_history
        .facts
        .iter()
        .filter(|fact| fact.flow == flow && (fact.span == HistorySpan::Game || fact.turn == turn));
    while let Some(fact) = facts.next() {
        let error = Cell::new(None);
        let moved = if let HistoryFactKind::Moved {
            object: Some(object),
            change,
        } = &fact.kind
        {
            let later = facts.clone().map(|fact| &fact.kind);
            Some(move_subject(engine, &named, object, change, later))
        } else {
            None
        };
        let known = fact.map_known(
            |reference| {
                let reference = match &moved {
                    Some(subject) => subject.as_ref()?,
                    None => reference,
                };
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

/// The departed objects that something other than the history names.
fn named_objects(closure: &super::Closure<'_>) -> BTreeMap<ObjectId, LastKnownId> {
    let query = closure.engine.rules_query();
    closure
        .past
        .keys()
        .filter_map(|id| query.last_known(*id).map(|row| (row.object.id, *id)))
        .collect()
}

/// The object that tells a move from the move of "another" one. A move that no
/// program can name keeps its characteristics without a snapshot. A spell that
/// became a permanent is named by that permanent (rule 400.7), because a
/// rebuilt root does not keep the succession of its objects.
fn move_subject<'a>(
    engine: &MagicEngine,
    named: &BTreeMap<ObjectId, LastKnownId>,
    object: &ObjectReference,
    change: &HistoryMove,
    later: impl Iterator<Item = &'a HistoryFactKind>,
) -> Option<ObjectReference> {
    let query = engine.rules_query();
    let retained = |object| named.get(&object).copied().map(ObjectReference::LastKnown);
    let moved = query.reference_object(object)?.id;
    let permanent = (change.to == Some(HistoryZone::Stack))
        .then(|| crate::game::filtered_history::resolved_permanent(query, object, later))
        .flatten()
        .and_then(|permanent| {
            if query.object(permanent).is_some() {
                Some(ObjectReference::Live(permanent))
            } else {
                retained(permanent)
            }
        });
    permanent.or_else(|| match object {
        ObjectReference::Live(_) => Some(object.clone()),
        ObjectReference::LastKnown(_) => retained(moved),
    })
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
    crate::game::starting_player::forget_setup(&mut after);
    for fact in facts {
        if !fact.kind.valid_cast_names(engine.card_pack().catalog()) {
            return Err(SimulationError::InvalidObservation);
        }
        let turn = binder.turn(fact.turn)?;
        let mut mapped = fact.try_map(
            |reference| binder.object(reference),
            |_| Ok(turn),
            |()| Ok(flow),
        )?;
        if let HistoryFactKind::Moved { change, object } = &mapped.kind
            && change.treasure_mana
            && (engine.card_pack().treasure_payment.is_none()
                || mapped.span != HistorySpan::Turn
                || mapped.turn != engine.active_flow().turn.turn
                || !possible_payment(engine, object.as_ref()))
        {
            return Err(SimulationError::InvalidObservation);
        }
        // These are single, public occurrences. No card identity is needed
        // to reconstruct the actor, even after a control or zone change.
        if let HistoryFactKind::Tallied {
            player,
            tally: PlayerTally::FaceDownEntry | PlayerTally::TurnedPermanentFaceUp,
            amount,
        } = &mapped.kind
            && (mapped.turn != engine.active_flow().turn.turn
                || mapped.span != HistorySpan::Turn
                || amount.get() != 1
                || !engine.card_pack().tracks_player_acts()
                || !engine.active_game().players.contains_key(player))
        {
            return Err(SimulationError::InvalidObservation);
        }
        if let Some((object, event)) = mapped.kind.permanent_event() {
            let observed = match event {
                Happening::TurnedFaceUp => engine.card_pack().watches_face_up_changes(),
                Happening::NoncombatDamaged => engine.card_pack().records_noncombat_damage(),
                Happening::Targeted
                | Happening::Tapped
                | Happening::Milled
                | Happening::RetainedDraw
                | Happening::Discarded
                | Happening::CountersPut(_)
                | Happening::AttackedPlayer(_)
                | Happening::CountersPutBy { .. }
                | Happening::ExcessDamaged(_)
                | Happening::TargetedBy(_) => false,
            };
            if mapped.turn != engine.active_flow().turn.turn
                || mapped.span != HistorySpan::Turn
                || !observed
                || !crate::state::valid_permanent_history(
                    &engine.state,
                    engine.state.active_instance(),
                    object,
                )
            {
                return Err(SimulationError::InvalidObservation);
            }
        }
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

/// A still-bound spell must have paid positive mana from an object. The
/// source can change types later, and once the spell leaves its payment
/// need no longer be in the graph (including when a permanent succeeds it).
fn possible_payment(engine: &MagicEngine, object: Option<&ObjectReference>) -> bool {
    use crate::state::{CastMethod, GameInt, ObjectRole, RulesSource};
    let Some(object) = object else {
        return true;
    };
    let Some(row) = engine.rules_query().reference_object(object) else {
        return false;
    };
    match &row.role {
        ObjectRole::Spell(spell) => {
            spell.cast_via != CastMethod::Copy
                && spell.payment.payments.iter().any(|paid| {
                    paid.amount > GameInt::ZERO
                        && match &paid.source {
                            RulesSource::Object(_) => true,
                            RulesSource::Rule(_)
                            | RulesSource::Ability(_)
                            | RulesSource::Format(_) => false,
                        }
                })
        }
        ObjectRole::Permanent(_) => true,
        ObjectRole::ZoneCard
        | ObjectRole::StackAbility(_)
        | ObjectRole::InherentAbility(_)
        | ObjectRole::Emblem { .. } => false,
    }
}

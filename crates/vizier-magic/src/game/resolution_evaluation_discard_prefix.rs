//! Rebuild a completed draw/discard request without applying its effects again.

use crate::SemanticDiscardPlacementOrigin;
use crate::game::{EngineFault, MagicEngine};
use crate::state::{
    DrawObservation, EvaluationRequest, HistoryFactKind, ObjectReference, ProgramEvaluation,
};
use vizier_core::{ObjectId, PlayerId};

pub(in crate::game) fn rebuild(
    engine: &MagicEngine,
    object: ObjectId,
    decision_player: PlayerId,
    cards: &[ObjectId],
    origin: SemanticDiscardPlacementOrigin,
) -> Result<ProgramEvaluation, EngineFault> {
    if cards.is_empty()
        || cards.len() > crate::MAX_ENUMERATED_OBJECT_CANDIDATES
        || cards
            .iter()
            .collect::<std::collections::BTreeSet<_>>()
            .len()
            != cards.len()
    {
        return Err(EngineFault::InvalidInFlightChoices);
    }
    if origin == SemanticDiscardPlacementOrigin::EvaluatedDiscard
        && let Some(result) =
            super::shuffle_hands::rebuild_discard_placement(engine, object, decision_player, cards)
    {
        return result;
    }
    if origin == SemanticDiscardPlacementOrigin::EvaluatedDiscard
        && let Some(held) = super::held_discard::rebuild(engine, object, cards)
    {
        if cards.iter().any(|card| {
            !crate::game::discard_replacement::card_in_hand(
                engine.rules_query(),
                decision_player,
                *card,
            )
        }) {
            return Err(EngineFault::InvalidInFlightChoices);
        }
        return Ok(held.evaluation);
    }
    let mut evaluation = match origin {
        SemanticDiscardPlacementOrigin::EvaluatedDiscard => {
            super::request_prefix::rebuild_discard_request(engine, object)?
        }
        SemanticDiscardPlacementOrigin::DrawObservation => {
            super::rebuild_draw_prefix(engine, object, decision_player)?
        }
        SemanticDiscardPlacementOrigin::Legacy => return Err(EngineFault::InvalidInFlightCursor),
    };
    if evaluation.requests.len() != 1 {
        return Err(EngineFault::InvalidInFlightCursor);
    }
    let player = match evaluation.requests.pop_front() {
        Some(EvaluationRequest::Discard(request))
            if origin == SemanticDiscardPlacementOrigin::EvaluatedDiscard =>
        {
            let (_, required) = super::discard::candidates(engine, request, cards)?;
            if request.player != decision_player || required != cards.len() {
                return Err(EngineFault::InvalidInFlightChoices);
            }
            request.player
        }
        // A conniving permanent's controller discards from their own hand.
        Some(EvaluationRequest::ConniveDiscard(request))
            if origin == SemanticDiscardPlacementOrigin::EvaluatedDiscard =>
        {
            let discard = crate::state::DiscardInstruction {
                player: request.player,
                chooser: request.player,
                count: request.count,
                only_if_drawn: false,
                revealed_spell_types: None,
            };
            let (_, required) = super::discard::candidates(engine, discard, cards)?;
            if request.player != decision_player || required != cards.len() {
                return Err(EngineFault::InvalidInFlightChoices);
            }
            request.player
        }
        Some(EvaluationRequest::Draw(request))
            if origin == SemanticDiscardPlacementOrigin::DrawObservation =>
        {
            let Some(DrawObservation::RevealAndDiscardUnlessCardTypes {
                allowed_type_mask,
                discard_nonmatching: false,
            }) = request.observation
            else {
                return Err(EngineFault::InvalidInFlightCursor);
            };
            if request.count != 1 || request.player != decision_player || cards.len() != 1 {
                return Err(EngineFault::InvalidInFlightChoices);
            }
            let flow = engine.active_flow_id();
            let turn = engine.active_flow().turn.turn;
            let last = engine
                .state
                .active_instance()
                .rules_history
                .facts
                .iter()
                .filter(|fact| fact.flow == flow && fact.turn == turn)
                .filter_map(|fact| match &fact.kind {
                    HistoryFactKind::Drew {
                        player,
                        card,
                        ordinal,
                    } if *player == decision_player => Some((*ordinal, card.clone())),
                    _ => None,
                })
                .max_by_key(|(ordinal, _)| *ordinal)
                .and_then(|(_, card)| card);
            if last != Some(ObjectReference::Live(cards[0]))
                || super::super::draw::card_types_allowed(
                    &engine.state,
                    &engine.pack,
                    &engine.characteristic_rules,
                    cards[0],
                    allowed_type_mask,
                )?
            {
                return Err(EngineFault::InvalidInFlightChoices);
            }
            request.player
        }
        _ => return Err(EngineFault::InvalidInFlightCursor),
    };
    if cards.iter().any(|card| {
        !crate::game::discard_replacement::card_in_hand(engine.rules_query(), player, *card)
    }) {
        return Err(EngineFault::InvalidInFlightChoices);
    }
    Ok(evaluation)
}

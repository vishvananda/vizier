//! Exile permission readers consume exact permitted incarnations. A private
//! predecessor is a native production witness, not a recipient identity.
#![forbid(clippy::wildcard_enum_match_arm)]
use std::borrow::Cow;

use crate::game::{effect_capture_layout, library_top_exile, linked_exile_mana, plot, warp};
use crate::state::{EffectKind, EffectState, ObjectReference, RulesSource, TypedValue};
use crate::{MagicEngine, SimulationError};

pub(super) fn project<'a>(
    engine: &MagicEngine,
    effect: &'a EffectState,
) -> Result<Option<Cow<'a, EffectState>>, SimulationError> {
    let EffectKind::Query(query) = &effect.kind else {
        return Ok(Some(Cow::Borrowed(effect)));
    };
    let tag = query.query;
    if tag == crate::state::imprint::LINKED_CARD {
        if !effect_capture_layout::query_captures_match(query, &effect.captured) {
            return Err(SimulationError::InvalidObservation);
        }
        return Ok(crate::state::imprint::current_card(&engine.state, effect)
            .map(|_| Cow::Borrowed(effect)));
    }
    if tag == crate::game::graveyard_spell_permission::USED_GRAVEYARD_GRANT {
        if crate::game::graveyard_spell_permission::spent_key(engine.rules_query(), effect)
            .is_none()
        {
            return Err(SimulationError::InvalidObservation);
        }
        return Ok(Some(Cow::Borrowed(effect)));
    }
    if tag == crate::game::play_grant::PLAY_GRANTED_CARD {
        if !effect_capture_layout::query_captures_match(query, &effect.captured) {
            return Err(SimulationError::InvalidObservation);
        }
        let Some(TypedValue::Object(card)) = effect.captured.first() else {
            return Err(SimulationError::InvalidObservation);
        };
        // The effect names one incarnation. Once the card has left its zone,
        // the reference is retained information and no grant can apply.
        return Ok(match card {
            ObjectReference::Live(card) => engine
                .rules_query()
                .object(*card)
                .map(|_| Cow::Borrowed(effect)),
            ObjectReference::LastKnown(_) => None,
        });
    }
    if tag == crate::state::REPLACEABLE_TOP_EXILE_GRANT {
        if !crate::game::top_exile_grant::validate(engine.rules_query(), effect) {
            return Err(SimulationError::InvalidObservation);
        }
        return Ok(Some(Cow::Borrowed(effect)));
    }
    if ![
        crate::game::airbend::AIRBEND_CAST,
        library_top_exile::PLAY_EXILED_CARD,
        linked_exile_mana::CAST_PERMISSION,
        linked_exile_mana::PAYMENT_NOTE,
        plot::PLOT_CAST,
        warp::WARP_PERMISSION,
        crate::game::gained_suspend::GAINED_SUSPEND,
    ]
    .contains(&tag)
    {
        return Ok(Some(Cow::Borrowed(effect)));
    }
    if !effect_capture_layout::query_captures_match(query, &effect.captured) {
        return Err(SimulationError::InvalidObservation);
    }
    let captured = if tag == crate::game::airbend::AIRBEND_CAST
        || tag == library_top_exile::PLAY_EXILED_CARD
        || card_then_facts(tag)
    {
        let Some(TypedValue::Object(reference)) = effect.captured.first() else {
            return Err(SimulationError::InvalidObservation);
        };
        if effect.source != RulesSource::Object(reference.clone()) {
            return Err(SimulationError::InvalidObservation);
        }
        Some(reference)
    } else {
        linked_exile_mana::permission_card(effect)
    };
    let current = captured.and_then(|reference| {
        linked_exile_mana::current_exiled_card(engine.rules_query(), reference)
    });
    if current.is_none() && captured.is_some_and(|value| matches!(value, ObjectReference::Live(_)))
    {
        // A private pre-move live card could still acquire its first exile
        // incarnation. Never omit a potentially future permission.
        return Err(SimulationError::IncompleteKnowledge);
    }
    if current.is_none() && tag != linked_exile_mana::PAYMENT_NOTE {
        // The original incarnation departed and its unique first successor
        // is no longer exiled. This grant can never become applicable again.
        return Ok(None);
    }
    let mut result = effect.clone();
    if tag == crate::game::airbend::AIRBEND_CAST
        || tag == library_top_exile::PLAY_EXILED_CARD
        || card_then_facts(tag)
    {
        let current = current.ok_or(SimulationError::InvalidObservation)?;
        result.source = RulesSource::Object(current.clone());
        result.captured = vec![TypedValue::Object(current)];
        if card_then_facts(tag) {
            result.captured.extend_from_slice(&effect.captured[1..]);
        }
    } else if tag == linked_exile_mana::CAST_PERMISSION {
        let current = current.ok_or(SimulationError::InvalidObservation)?;
        result.captured = vec![TypedValue::Bool(true), TypedValue::Object(current)];
    } else {
        // The name previously disclosed in public exile identifies the
        // mana even after the old exile incarnation stops being castable.
        // Keep that public witness, without following it into another zone.
        let disclosed =
            current.or_else(|| captured.and_then(|card| departed_public_exile(engine, card)));
        let offset = if captured.is_some() { 2 } else { 1 };
        result.captured = vec![TypedValue::Bool(disclosed.is_some())];
        if let Some(disclosed) = disclosed {
            result.captured.push(TypedValue::Object(disclosed));
        }
        result
            .captured
            .extend_from_slice(&effect.captured[offset..]);
    }
    Ok(Some(Cow::Owned(result)))
}

fn departed_public_exile(
    engine: &MagicEngine,
    captured: &ObjectReference,
) -> Option<ObjectReference> {
    let query = engine.rules_query();
    let predecessor = query.reference_object(captured)?;
    let exile = engine.location(crate::state::ZoneKind::Exile, None);
    let mut candidates = engine.state.last_known.iter().filter(|(_, snapshot)| {
        snapshot.game == predecessor.game
            && snapshot.object.location == exile
            && snapshot.visibility == crate::state::VisibilityScope::Public
            && snapshot
                .object
                .representation
                .card_like()
                .is_some_and(|card| card.face.face_down.is_none())
            && (snapshot.object.id == predecessor.id
                || snapshot.object.provenance.prior_object == Some(predecessor.id))
    });
    let (id, _) = candidates.next()?;
    candidates
        .next()
        .is_none()
        .then_some(ObjectReference::LastKnown(id))
}

/// A permission whose first capture is the exiled card and whose source is
/// that card: the later captures are facts that the root keeps.
fn card_then_facts(tag: crate::state::RuleTag) -> bool {
    [
        plot::PLOT_CAST,
        warp::WARP_PERMISSION,
        crate::game::gained_suspend::GAINED_SUSPEND,
    ]
    .contains(&tag)
}

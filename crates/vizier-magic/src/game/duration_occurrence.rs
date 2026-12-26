//! Ends the effects that last until a player does something (rule 611.2a).

use vizier_core::ObjectId;
use vizier_rules::DurationEvent;

use crate::state::{
    AffectedSetPolicy, CommittedEvent, Duration, EffectKind, EffectState, MagicEventKind,
    MagicState, ObjectReference, ObjectRole, RulesSource, ZoneKind, ZoneTransition,
};

use super::EngineFault;
use super::evaluator::{RuntimeLookup, RuntimeQueries};
use super::query::RulesQuery;
use super::query_environment::RulesEnvironment;

/// The removals that one zone change causes. Only a change in which a creature
/// spell is cast or a player planeswalks reads the effects, once for each.
pub(super) fn after_event(
    state: &MagicState,
    queries: RulesEnvironment<'_>,
    event: &MagicEventKind,
) -> Result<Vec<MagicEventKind>, EngineFault> {
    let MagicEventKind::ZoneChanged(batch) = event else {
        return Ok(Vec::new());
    };
    let mut happened = Vec::new();
    // The cards that this change casts from exile.
    let mut exiled_from = Vec::new();
    for transition in &batch.transitions {
        let Some(game) = transition.successors.first().map(|row| row.object.game) else {
            continue;
        };
        if super::player_action_triggers::is_planeswalk(state, queries.pack, transition) {
            happened.push((game, DurationEvent::Planeswalk));
        }
        if super::variant_deck::leaves_a_face_up_plane(state, queries.pack, transition) {
            happened.push((game, DurationEvent::PlaneswalkAwayFromPlane));
        }
        if casts_creature_spell(state, queries, transition)? {
            happened.push((game, DurationEvent::CreatureSpellCast));
        }
        if let Some(card) = cast_from_exile(state, queries, transition) {
            exiled_from.push((game, card));
        }
    }
    if happened.is_empty() && exiled_from.is_empty() {
        return Ok(Vec::new());
    }
    Ok(state
        .active_effects()
        .filter(|(_, value)| {
            let Duration::UntilOccurrence { scope, event } = value.duration else {
                return false;
            };
            match event {
                DurationEvent::Planeswalk
                | DurationEvent::PlaneswalkAwayFromPlane
                | DurationEvent::CreatureSpellCast => happened.contains(&(scope.game, event)),
                DurationEvent::SourceCardCastFromExile => source_object(state, queries, value)
                    .is_some_and(|card| exiled_from.contains(&(scope.game, card))),
            }
        })
        .map(|(effect, value)| MagicEventKind::EffectRemoved {
            effect,
            before: Box::new(value.clone()),
        })
        .collect())
}

/// Whether these events ended a grant to `object` that lasted until an act:
/// the object can then lack an ability that it used to pay for that act.
pub(super) fn ended_a_grant_to(events: &[CommittedEvent], object: ObjectId) -> bool {
    let affects = |affected: &AffectedSetPolicy| match affected {
        AffectedSetPolicy::Locked(objects) | AffectedSetPolicy::LockedSpellToPermanent(objects) => {
            objects.contains(&ObjectReference::Live(object))
        }
        AffectedSetPolicy::Dynamic(_) | AffectedSetPolicy::PerPart(_) => false,
    };
    events.iter().any(|event| {
        let MagicEventKind::EffectRemoved { before, .. } = &event.kind else {
            return false;
        };
        matches!(before.duration, Duration::UntilOccurrence { .. })
            && matches!(&before.kind, EffectKind::Continuous(change) if affects(&change.affected))
    })
}

/// The object that is the source of the effect, also after it has moved.
fn source_object(
    state: &MagicState,
    queries: RulesEnvironment<'_>,
    value: &EffectState,
) -> Option<ObjectId> {
    let RulesSource::Object(reference) = &value.source else {
        return None;
    };
    queries
        .query(state)
        .reference_object(reference)
        .map(|object| object.id)
}

/// The card that this change casts from exile.
fn cast_from_exile(
    state: &MagicState,
    queries: RulesEnvironment<'_>,
    transition: &ZoneTransition,
) -> Option<ObjectId> {
    let exile = queries
        .query(state)
        .optional_location(ZoneKind::Exile, None)?;
    let casts = transition.from.location == exile
        && !matches!(transition.last_known.object.role, ObjectRole::Spell(_))
        && transition
            .successors
            .iter()
            .any(|row| matches!(row.object.role, ObjectRole::Spell(_)));
    casts.then_some(transition.old_object)
}

/// For a duration that the cast of the source card ends, the card that the
/// source became in exile. The effect keeps it as its source: the card there
/// is public, and the object that it was in a hand is not. A card that has
/// left exile cannot end the effect any more (rule 400.7).
pub(super) fn exiled_source(
    query: RulesQuery<'_>,
    duration: &Duration,
    source: &ObjectReference,
) -> Option<ObjectReference> {
    let Duration::UntilOccurrence {
        event: DurationEvent::SourceCardCastFromExile,
        ..
    } = duration
    else {
        return None;
    };
    let exile = query.optional_location(ZoneKind::Exile, None)?;
    match query.immediate_successor_in_region(source, exile) {
        RuntimeLookup::Present(card) => Some(card),
        RuntimeLookup::Absent | RuntimeLookup::Unavailable => None,
    }
}

/// Rule 601.2a: a spell that was already a spell is not cast again.
fn casts_creature_spell(
    state: &MagicState,
    queries: RulesEnvironment<'_>,
    transition: &ZoneTransition,
) -> Result<bool, EngineFault> {
    if matches!(transition.last_known.object.role, ObjectRole::Spell(_)) {
        return Ok(false);
    }
    let Some(spell) = transition
        .successors
        .iter()
        .find(|row| matches!(row.object.role, ObjectRole::Spell(_)))
    else {
        return Ok(false);
    };
    let characteristics = queries
        .query(state)
        .current_characteristics_shared(spell.object.id)
        .map_err(|_| EngineFault::Characteristics)?;
    Ok(characteristics
        .type_line
        .card_types
        .iter()
        .any(|card_type| queries.pack.creature_type() == Some(*card_type)))
}

#[cfg(test)]
#[path = "duration_occurrence_tests.rs"]
mod tests;

//! Triggered abilities that a resolving spell or ability created (rule 603.7).
//!
//! The watching ability is an ordinary triggered ability, so the matchers of
//! printed triggers decide what it observes. Its controller is the creator's
//! controller and its source is the creator's source, which may have left
//! (rule 603.7d to 603.7f).
//!
//! Each call costs one match of one ability against one zone change.

use vizier_content_magic::TriggerEventKind;
use vizier_core::EventSeq;

use super::super::departure_limits::instances::Before;
use super::super::{ObservedTrigger, observation};
use super::{EngineFault, collect_catalog_triggers};
use crate::game::created_watchers;
use crate::game::query::RulesQuery;
use crate::game::trigger_rule::{Cause, Rules};
use crate::state::{
    DelayedTriggerEffect, EffectState, MagicEventKind, ObjectReference, RulesSource, TypedValue,
};

/// Puts the triggers of one created watcher for one zone change on `output`,
/// and reports whether there is at least one.
pub(super) fn observe(
    query: RulesQuery<'_>,
    (rules, causes): (&Rules, &[Cause]),
    (effect, delayed): (&EffectState, &DelayedTriggerEffect),
    observed: &observation::ObservedZoneChange,
    caused_by: EventSeq,
    output: &mut Vec<ObservedTrigger>,
    designations: &mut Vec<MagicEventKind>,
) -> Result<bool, EngineFault> {
    let ability = query
        .pack
        .catalog()
        .ability(delayed.ability)
        .ok_or(EngineFault::AbilityDefinition)?;
    let event = ability
        .trigger
        .as_ref()
        .ok_or(EngineFault::AbilityDefinition)?
        .event;
    let controller = effect
        .controller
        .ok_or(EngineFault::UnsupportedTriggerEffect)?;
    let RulesSource::Object(source) = &effect.source else {
        return Err(EngineFault::UnsupportedTriggerEffect);
    };
    // A cast is also a move to the stack. A spell watcher sees only the cast
    // and a zone watcher sees only the other moves.
    let cast = observation::is_spell_cast(observed);
    if event == TriggerEventKind::SpellCast {
        // A watcher that was given a player watches the spells of that
        // player only.
        let another = matches!(
            effect.captured.first(),
            Some(TypedValue::Player(player)) if observed.controller != Some(*player)
        );
        if !cast
            || another
            || !observation::spell_cast_matches(query, ability, observed, controller, source)?
        {
            return Ok(false);
        }
        let captured = super::super::super::storm::cast_captures(
            query,
            ability,
            &observed.reference,
            observed.controller,
        )?;
        output.push(ObservedTrigger {
            address: query.address(),
            ability: ability.clone(),
            source: source.clone(),
            controller,
            caused_by,
            captured,
        });
        let last = output.len() - 1;
        created_watchers::give_kept(&effect.captured, &mut output[last..]);
        return Ok(true);
    }
    if event != TriggerEventKind::ZoneChange {
        // The collector of the event offers it to the watcher.
        return Ok(false);
    }
    if cast || !names(effect, observed) {
        return Ok(false);
    }
    // A source that cannot be read would silently stop the watcher.
    let old_object = query
        .reference_object(source)
        .ok_or(EngineFault::ZoneTriggerMissingMetadata)?
        .id;
    let watching = observation::TriggerSource {
        address: query.address(),
        reference: source.clone(),
        old_object,
        abilities: vec![delayed.ability],
        controller,
        last_known: false,
        stack_source: false,
    };
    let before = output.len();
    collect_catalog_triggers(
        query,
        // The watcher is one ability, whatever its source has.
        (rules, causes, &Before::default()),
        std::slice::from_ref(&watching),
        observed,
        caused_by,
        output,
        designations,
    )?;
    created_watchers::give_kept(&effect.captured, &mut output[before..]);
    Ok(output.len() > before)
}

/// Whether this change concerns the object that the watcher recorded, if it
/// recorded one (rule 603.7c). A move rewrites the record to that
/// incarnation's last known information, so a later incarnation of the card
/// is another object (rule 400.7).
fn names(effect: &EffectState, observed: &observation::ObservedZoneChange) -> bool {
    let Some(TypedValue::Object(watched)) = effect.captured.first() else {
        return true;
    };
    match watched {
        ObjectReference::Live(object) => {
            *object == observed.old_object || observed.reference == *watched
        }
        ObjectReference::LastKnown(last_known) => Some(*last_known) == observed.old_lki,
    }
}

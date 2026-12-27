//! A static rule that gives replicate or casualty to the spells of a player
//! (rules 601.2b, 611.3, 702.56a and 702.153a). The rule links the trigger of
//! the keyword, which states the cost. The casting election offers that
//! trigger as it offers a printed replicate. Equal grants of one card share
//! the trigger, and the elected count states all their payments. A printed
//! casualty has its own election, so the two are paid apart (rule 702.153b).

#![forbid(clippy::wildcard_enum_match_arm)]

use vizier_content_magic::{AbilityDefId, DefinitionCatalog, TriggerCapture};
use vizier_rules::{SpellAbility, SpellChange};

use super::MagicEngine;
use super::in_flight::InFlightSubject;
use crate::state::{ObjectRole, ObjectState};

/// Whether the triggered ability copies its spell for each payment.
pub(super) fn is_replicate(catalog: &DefinitionCatalog, id: AbilityDefId) -> bool {
    catalog
        .ability(id)
        .and_then(|ability| ability.trigger.as_ref())
        .is_some_and(|trigger| {
            matches!(
                trigger.captures.as_slice(),
                [TriggerCapture::ReplicatePayments(_)]
            )
        })
}

fn elected(change: &SpellChange) -> bool {
    matches!(
        change,
        SpellChange::GrantAbility(SpellAbility::Replicate | SpellAbility::Casualty(_))
    )
}

/// The abilities that the static rules give the spell of `subject` for an
/// elected payment, one entry for each rule. One pass over the live rules,
/// and one test of the spell for each rule.
pub(super) fn grants(engine: &MagicEngine, subject: InFlightSubject) -> Vec<AbilityDefId> {
    let (InFlightSubject::Cast(object) | InFlightSubject::CastBack(object)) = subject else {
        return Vec::new();
    };
    if !engine.pack.links_spell_triggers() {
        return Vec::new();
    }
    let Some(player) = engine
        .in_flight
        .as_ref()
        .map(|cursor| cursor.meta.player)
        .or_else(|| engine.priority_holder())
    else {
        return Vec::new();
    };
    let query = engine.rules_query();
    let live = engine.live_static_restrictions().unwrap_or_default();
    let rules = super::standing_spells::rules(query, &live, player, elected);
    if rules.is_empty() {
        return Vec::new();
    }
    let Ok(characteristics) = engine.current_characteristics(object) else {
        return Vec::new();
    };
    let choices =
        super::cost_increase_targeting::subject_target_choices(engine.in_flight.as_ref(), subject)
            .cloned()
            .unwrap_or_default();
    let face = super::cost_spell_filter::chosen_face(engine, subject, object);
    let Some(spell) = super::cost_spell_filter::announced(
        query,
        object,
        face,
        &characteristics,
        &choices.variables,
    ) else {
        return Vec::new();
    };
    rules
        .iter()
        .filter(|rule| {
            !super::standing_spells::changes_to(
                query,
                std::slice::from_ref(*rule),
                player,
                object,
                &spell,
                elected,
            )
            .is_empty()
        })
        .filter_map(|rule| super::standing_spells::linked_trigger(query, rule).ok())
        .collect()
}

/// `abilities` of the spell with the replicate abilities that it was paid for
/// and that its card does not print. They belong to the spell, also after
/// their source left.
pub(super) fn stack_abilities(
    catalog: &DefinitionCatalog,
    object: &ObjectState,
    mut abilities: Vec<AbilityDefId>,
) -> Vec<AbilityDefId> {
    if let ObjectRole::Spell(spell) = &object.role {
        for id in spell.choices.replicate_payments().keys() {
            if is_replicate(catalog, *id) && !abilities.contains(id) {
                abilities.push(*id);
            }
        }
    }
    abilities
}

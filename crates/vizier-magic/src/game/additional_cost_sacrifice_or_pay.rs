use super::super::MagicEngine;
use super::super::in_flight::InFlightSubject;
use crate::state::{ObjectReference, StackChoices, ZoneKind};
use vizier_content_magic::AdditionalCostDefinition;
use vizier_core::{ObjectId, PlayerId};

pub(in crate::game) fn surcharge(
    engine: &MagicEngine,
    subject: InFlightSubject,
    choices: &StackChoices,
) -> u16 {
    if choices.ordered_objects.len() > engine.static_sacrifice_count(subject) {
        return 0;
    }
    engine
        .ability_for_subject(subject)
        .and_then(|ability| {
            ability.additional_costs.iter().find_map(|cost| match cost {
                AdditionalCostDefinition::SacrificePermanentOrPay { amount, .. } => Some(*amount),
                _ => None,
            })
        })
        .unwrap_or(0)
}

/// The typed mana route is added only when the printed sacrifice was not chosen.
pub(in crate::game) fn typed_surcharge<'a>(
    engine: &'a MagicEngine,
    subject: InFlightSubject,
    choices: &StackChoices,
) -> Option<&'a vizier_content_magic::ManaCostExpr> {
    if choices.ordered_objects.len() > engine.static_sacrifice_count(subject) {
        return None;
    }
    engine
        .ability_for_subject(subject)?
        .additional_costs
        .iter()
        .find_map(|cost| match cost {
            AdditionalCostDefinition::SacrificePermanentOrPayMana { mana, .. } => Some(mana),
            _ => None,
        })
}

pub(super) fn preflight_choices(
    engine: &MagicEngine,
    player: PlayerId,
    subject: InFlightSubject,
    choices: &StackChoices,
) -> StackChoices {
    if choices.ordered_objects.is_empty()
        && let Some(ability) = engine.ability_for_subject(subject)
        && let [
            AdditionalCostDefinition::SacrificePermanentOrPay { predicate, .. }
            | AdditionalCostDefinition::SacrificePermanentOrPayMana { predicate, .. },
        ] = ability.additional_costs.as_slice()
        && let Some(completed) = completion(engine, player, subject, predicate, choices)
    {
        return completed;
    }
    choices.clone()
}

/// Complete a prospective route without sharing one sacrifice between costs.
/// Printed sacrifices precede static taxes; the mana route contains only taxes.
pub(super) fn completion(
    engine: &MagicEngine,
    player: PlayerId,
    subject: InFlightSubject,
    predicate: &vizier_content_magic::TargetPredicate,
    choices: &StackChoices,
) -> Option<StackChoices> {
    let mut routes = Vec::new();
    if choices.ordered_objects.is_empty() {
        for object in candidates(engine, player, subject, predicate) {
            let mut route = choices.clone();
            route.ordered_objects.push(ObjectReference::Live(object));
            routes.push((route, 1));
        }
    } else if choices.ordered_objects.first().is_some_and(|reference| {
        matches!(reference, ObjectReference::Live(object)
            if engine.sacrifice_cost_object_matches(player, subject, predicate, *object))
    }) {
        routes.push((choices.clone(), 1));
    }
    routes.push((choices.clone(), 0));
    for (mut route, printed) in routes {
        let Some(available) = engine.complete_static_sacrifices(player, subject, &route, printed)
        else {
            continue;
        };
        route
            .ordered_objects
            .extend(available.into_iter().map(ObjectReference::Live));
        if engine.additional_costs_satisfied(player, subject, &route) {
            return Some(route);
        }
    }
    None
}

pub(super) fn pending_objects(
    engine: &MagicEngine,
    player: PlayerId,
    subject: InFlightSubject,
    predicate: &vizier_content_magic::TargetPredicate,
    choices: &StackChoices,
) -> Vec<ObjectId> {
    let mut objects =
        engine.static_sacrifice_options(player, subject, &[], &choices.ordered_objects);
    match choices.ordered_objects.as_slice() {
        [] => objects.extend(candidates(engine, player, subject, predicate)),
        [first @ ObjectReference::Live(object), rest @ ..]
            if engine.sacrifice_cost_object_matches(player, subject, predicate, *object) =>
        {
            objects.extend(engine.static_sacrifice_options(
                player,
                subject,
                std::slice::from_ref(first),
                rest,
            ));
        }
        _ => {}
    }
    let mut seen = std::collections::BTreeSet::new();
    objects.retain(|object| {
        if !seen.insert(*object) {
            return false;
        }
        let mut prefix = choices.clone();
        prefix.ordered_objects.push(ObjectReference::Live(*object));
        completion(engine, player, subject, predicate, &prefix).is_some()
    });
    objects
}

fn candidates(
    engine: &MagicEngine,
    player: PlayerId,
    subject: InFlightSubject,
    predicate: &vizier_content_magic::TargetPredicate,
) -> Vec<ObjectId> {
    engine
        .objects_in(engine.location(ZoneKind::Battlefield, None))
        .iter()
        .copied()
        .filter(|object| {
            engine.sacrifice_cost_object_matches(player, subject, predicate, *object)
                && !engine.selected_mana_activation_disposes(*object)
        })
        .collect()
}

#[cfg(test)]
#[path = "additional_cost_sacrifice_or_pay_tests.rs"]
pub(in crate::game) mod tests;

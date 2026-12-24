//! The cards that a player may choose from outside the game (rule 400.11).
#![forbid(clippy::wildcard_enum_match_arm)]

use vizier_core::PlayerId;
use vizier_rules::ObjectPredicate;

use super::evaluator::PredicateInput;
use super::query::RulesQuery;
use crate::state::{
    CardComponentId, EventTransaction, ObjectReference, RuleTag, TextWordSubstitution, ZoneKind,
};

/// The cards of the pool that satisfy the predicate, then the cards of `also`.
/// A card outside the game is no object, so the predicate reads the object that
/// the card would be in its owner's hand: its printed values, with its
/// characteristic-defining abilities (rules 400.11c and 604.3). One pass over
/// the pool and one over `also`.
pub(in crate::game) fn candidates(
    query: &RulesQuery<'_>,
    player: PlayerId,
    predicate: &ObjectPredicate,
    inputs: &[PredicateInput<'_>],
    substitutions: &[TextWordSubstitution],
    also: &[ObjectReference],
) -> Option<Vec<CardComponentId>> {
    let mut pool = query
        .magic_state()
        .outside_game_components(query.address().game, player)
        .ok()?;
    if let Some(domain) = query.cost_regions {
        if domain.outside_unobserved(player) != 0 {
            return None;
        }
        pool.retain(|component| !domain.excludes_outside(*component));
    }
    if !matches!(predicate, ObjectPredicate::All(terms) if terms.is_empty()) {
        pool = matching(query, player, pool, predicate, inputs, substitutions)?;
    }
    let mut seen = pool
        .iter()
        .copied()
        .collect::<std::collections::BTreeSet<_>>();
    for reference in also {
        let ObjectReference::Live(object) = reference else {
            continue;
        };
        // A token or a copy is no card, and a face-down card of exile has no
        // characteristics (rule 406.3).
        let Some(card) = query
            .object(*object)
            .and_then(|object| object.representation.card_like())
        else {
            continue;
        };
        if card.face.face_down.is_none()
            && let &[component] = card.components()
            && query.magic_state().component_owner(component) == Some(player)
            && seen.insert(component)
        {
            pool.push(component);
        }
    }
    Some(pool)
}

fn matching(
    query: &RulesQuery<'_>,
    player: PlayerId,
    pool: Vec<CardComponentId>,
    predicate: &ObjectPredicate,
    inputs: &[PredicateInput<'_>],
    substitutions: &[TextWordSubstitution],
) -> Option<Vec<CardComponentId>> {
    let location = query.optional_location(ZoneKind::Hand, Some(player))?;
    let mut state = query.magic_state().clone();
    let mut transaction = EventTransaction::new(
        &mut state,
        super::command::MAXIMUM_EVENT_TRANSACTION_ENTRIES,
    );
    let mut staged = Vec::new();
    let mut cards = Vec::with_capacity(pool.len());
    for component in pool {
        let event =
            super::outside_game_entry::create(query.pack, location, transaction.state(), component)
                .ok()?;
        let crate::state::MagicEventKind::ObjectCreated { object, .. } = &event else {
            return None;
        };
        cards.push((component, object.id));
        super::opening_hands::stage(&mut transaction, &mut staged, event, RuleTag(400)).ok()?;
    }
    let held = super::query_environment::RulesEnvironment::new(
        query.pack,
        query.characteristic_rules,
        query.cost_regions,
    )
    .for_flow(transaction.state(), query.address())
    .ok()?;
    let mut matched = Vec::new();
    for (component, object) in cards {
        if super::evaluator::predicate_holds(
            &held,
            &ObjectReference::Live(object),
            predicate,
            inputs,
            substitutions,
        )
        .ok()?
        {
            matched.push(component);
        }
    }
    Some(matched)
}

//! CR 701.68 cost selection and counter placement share the ordinary payment plan.
use super::MagicEngine;
use super::evaluator::RuntimeQueries;
use crate::state::{MagicEventKind, ObjectReference, TargetRef, ZoneKind};
use vizier_content_magic::TargetPredicate;
use vizier_core::{ObjectId, PlayerId};

pub(super) fn matches(
    engine: &MagicEngine,
    player: PlayerId,
    amount: u16,
    object: ObjectId,
) -> bool {
    let Some(creature) = engine
        .pack
        .catalog()
        .registries
        .card_types
        .id_for("Creature")
    else {
        return false;
    };
    amount > 0
        && super::forbidden_change::can_receive(
            engine.rules_query(),
            object,
            super::source_counter::kind_id(vizier_content_magic::CounterKind::MinusOneMinusOne),
        )
        && engine
            .state
            .objects()
            .get(object)
            .is_some_and(|state| state.location == engine.location(ZoneKind::Battlefield, None))
        && super::query::predicate_matches(
            engine,
            &TargetPredicate::SourceControllerPermanentTypes(vec![creature]),
            player,
            None,
            &TargetRef::Object(object),
        )
}

pub(super) fn objects(engine: &MagicEngine, player: PlayerId, amount: u16) -> Vec<ObjectId> {
    engine
        .objects_in(engine.location(ZoneKind::Battlefield, None))
        .iter()
        .copied()
        .filter(|object| matches(engine, player, amount, *object))
        .collect()
}

/// The greatest toughness among creatures that the player controls, or zero.
/// One pass over the battlefield.
pub(super) fn greatest_toughness(engine: &MagicEngine, player: PlayerId) -> i64 {
    let query = engine.rules_query();
    objects(engine, player, 1)
        .into_iter()
        .filter_map(|object| {
            RuntimeQueries::object_toughness(&query, &ObjectReference::Live(object))
        })
        .fold(0, i64::max)
}

pub(super) fn plan(
    engine: &MagicEngine,
    player: PlayerId,
    amount: u16,
    objects: &[ObjectReference],
    mutations: &mut Vec<MagicEventKind>,
) -> Option<()> {
    let [ObjectReference::Live(object)] = objects else {
        return None;
    };
    matches(engine, player, amount, *object).then_some(())?;
    super::source_counter::change(
        engine,
        &objects[0],
        vizier_content_magic::CounterKind::MinusOneMinusOne.runtime_tag(),
        i64::from(amount),
        mutations,
    )
    .ok()
}

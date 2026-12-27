//! Source-aware resolution choice filtering. Mana value is Magic vocabulary;
//! the library movement, reveal and shuffle remain the existing procedures.
use super::query::RulesQuery;
use crate::state::{ObjectReference, TargetRef};
use vizier_content_magic::{AbilityZone, TargetPredicate};
use vizier_core::PlayerId;

#[cfg(test)]
#[path = "query_transmute_tests.rs"]
pub(super) mod tests;

pub(super) fn matches(
    query: RulesQuery<'_>,
    predicate: &TargetPredicate,
    controller: PlayerId,
    source: &ObjectReference,
    target: &TargetRef,
) -> bool {
    // Transfigure searches for a creature card only (rule 702.71a).
    let creature =
        *predicate == TargetPredicate::SourceControllerLibraryCreatureCardWithSourceManaValue;
    // A choice during a resolution is made for the controller of the ability,
    // so "you control" in its test names that player (rule 109.5).
    if matches!(predicate, TargetPredicate::PermanentCharacteristics { .. }) {
        return matches!(target, TargetRef::Object(object) if super::query::permanent_characteristics_match(
            query,
            *object,
            predicate,
            Some(controller),
            Some(source),
        ));
    }
    if !creature && *predicate != TargetPredicate::SourceControllerLibraryCardWithSourceManaValue {
        return super::query::predicate_matches(query, predicate, controller, None, target);
    }
    let TargetRef::Object(object) = target else {
        return false;
    };
    super::query::source_controller_zone_card_matches(
        query,
        AbilityZone::Library,
        controller,
        *object,
        &[],
        None,
    ) && (!creature
        || super::query::object_card_has_type(
            query,
            *object,
            query
                .pack
                .catalog()
                .registries
                .card_types
                .id_for("Creature"),
        ))
        && query
            .object_reference_mana_value(source)
            .is_some_and(|source_value| {
                query.object_reference_mana_value(&ObjectReference::Live(*object))
                    == Some(source_value)
            })
}

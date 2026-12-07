//! CR 207.2c compares creature subtypes, including a departed source's LKI.
use super::query::RulesQuery;
use crate::state::{ObjectReference, ZoneKind};
use vizier_core::PlayerId;

#[path = "kinship_related_objects.rs"]
mod related_objects;
pub(super) use related_objects::shared_creature_type_objects;

pub(super) fn shares_top(
    query: RulesQuery<'_>,
    source: &ObjectReference,
    player: PlayerId,
) -> Option<bool> {
    query.player(player)?;
    let library = query.location(ZoneKind::Library, Some(player));
    let Some(top) = query.objects_in(library).last() else {
        return Some(false);
    };
    share_objects(query, source, &ObjectReference::Live(*top))
}

pub(super) fn share_objects(
    query: RulesQuery<'_>,
    left: &ObjectReference,
    right: &ObjectReference,
) -> Option<bool> {
    let subtypes = |reference: &ObjectReference| match reference {
        ObjectReference::Live(object) => Some(
            query
                .current_characteristics_shared(*object)
                .ok()?
                .type_line
                .subtypes
                .clone(),
        ),
        ObjectReference::LastKnown(known) => Some(
            query
                .last_known(*known)?
                .characteristics
                .type_line
                .subtypes
                .clone(),
        ),
    };
    let left = subtypes(left)?;
    let right = subtypes(right)?;
    Some(
        query
            .pack
            .creature_types
            .iter()
            .any(|ty| left.contains(ty) && right.contains(ty)),
    )
}

#[cfg(test)]
#[path = "kinship_tests.rs"]
mod tests;

#[cfg(test)]
pub(super) fn assert_type_and_visibility_contract() {
    related_objects::assert_relation_contract();
    tests::creature_type_comparison_and_look_reveal_visibility_are_distinct();
}

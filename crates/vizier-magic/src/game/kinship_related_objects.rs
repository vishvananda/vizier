use super::RulesQuery;
use crate::state::{ObjectReference, ZoneKind};
use std::collections::BTreeSet;
use vizier_content_magic::PermanentType;
use vizier_core::ObjectId;

pub(in crate::game) fn shared_creature_type_objects(
    query: RulesQuery<'_>,
    subject: &ObjectReference,
) -> Option<BTreeSet<ObjectId>> {
    let subtypes = match subject {
        ObjectReference::Live(object) => {
            let current = query.current_characteristics_shared(*object).ok()?;
            current.type_line.subtypes.clone()
        }
        ObjectReference::LastKnown(known) => {
            let last_known = query.last_known(*known)?;
            last_known.characteristics.type_line.subtypes.clone()
        }
    };
    let creature_type = query.pack.permanent_type_id(PermanentType::Creature)?;
    let battlefield = query.location(ZoneKind::Battlefield, None);
    let mut related = BTreeSet::new();
    for object in query.rules_objects_in(battlefield) {
        let current = query.current_characteristics_shared(object).ok()?;
        if current.type_line.card_types.contains(&creature_type)
            && query
                .pack
                .creature_types
                .iter()
                .any(|kind| subtypes.contains(kind) && current.type_line.subtypes.contains(kind))
        {
            related.insert(object);
        }
    }
    Some(related)
}

#[cfg(test)]
#[path = "kinship_related_objects_tests.rs"]
mod tests;

#[cfg(test)]
pub(super) fn assert_relation_contract() {
    tests::shared_creature_type_relation_includes_matching_creatures_only();
}

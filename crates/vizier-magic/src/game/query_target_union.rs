use super::RulesQuery;
use crate::state::ObjectRole;
use vizier_content_magic::{CardTypeId, SubtypeId};
use vizier_core::ObjectId;

pub(super) fn matches(
    engine: RulesQuery<'_>,
    object: ObjectId,
    card_types: &[CardTypeId],
    subtypes: &[SubtypeId],
) -> bool {
    engine
        .object(object)
        .is_some_and(|value| matches!(value.role, ObjectRole::Permanent(_)))
        && engine
            .current_characteristics_shared(object)
            .is_ok_and(|current| {
                card_types
                    .iter()
                    .any(|card_type| current.type_line.card_types.contains(card_type))
                    || subtypes
                        .iter()
                        .any(|subtype| current.type_line.subtypes.contains(subtype))
            })
}

pub(super) fn matches_subtypes(
    engine: RulesQuery<'_>,
    object: ObjectId,
    subtypes: &[SubtypeId],
) -> bool {
    engine
        .object(object)
        .is_some_and(|value| matches!(value.role, ObjectRole::Permanent(_)))
        && engine
            .current_characteristics_shared(object)
            .is_ok_and(|current| {
                subtypes
                    .iter()
                    .any(|subtype| current.type_line.subtypes.contains(subtype))
            })
}

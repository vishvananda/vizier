//! Creation provenance identifies one runtime incarnation, not its definition.

use super::query::RulesQuery;
use crate::state::{CardSubstrate, ObjectReference, ObjectRole};

/// The permanent that a copy of the object at `source` records, so that the
/// abilities of its values still name that permanent (rule 201.5a). Only a
/// permanent is recorded: one that left has no counters to read.
pub(super) fn creator_of_copy<'a>(
    query: impl Into<RulesQuery<'a>>,
    source: &ObjectReference,
) -> Option<ObjectReference> {
    let query = query.into();
    let creator = creator(query, source)??;
    let ObjectReference::Live(id) = creator else {
        return None;
    };
    matches!(query.object(id)?.role, ObjectRole::Permanent(_)).then_some(creator)
}

/// The object whose effect created the token `object`, or for a copy the one
/// of the values that it took; nothing for an object that no effect created.
/// `None` is an object that does not exist.
pub(super) fn creator<'a>(
    query: impl Into<RulesQuery<'a>>,
    object: &ObjectReference,
) -> Option<Option<ObjectReference>> {
    let object = query.into().reference_object(object)?;
    let card = object.representation.card_like();
    if let Some(copy) = card.and_then(|card| card.copy.as_ref()) {
        return Some(copy.creator.clone());
    }
    Some(
        match object
            .representation
            .card_like()
            .map(|card| &card.substrate)
        {
            Some(CardSubstrate::Token { created_by, .. }) => Some(created_by.clone()),
            Some(
                CardSubstrate::Components { .. }
                | CardSubstrate::Opaque { .. }
                | CardSubstrate::Virtual { .. },
            )
            | None => None,
        },
    )
}

pub(super) fn created_by<'a>(
    query: impl Into<RulesQuery<'a>>,
    object: &ObjectReference,
    creator: &ObjectReference,
) -> Option<bool> {
    let query = query.into();
    let object = query.reference_object(object)?;
    let expected = query.reference_object(creator)?.id;
    let Some(CardSubstrate::Token { created_by, .. }) = object
        .representation
        .card_like()
        .map(|card| &card.substrate)
    else {
        return Some(false);
    };
    Some(query.reference_object(created_by)?.id == expected)
}

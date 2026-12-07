//! Creation provenance identifies one runtime incarnation, not its definition.

use super::query::RulesQuery;
use crate::state::{CardSubstrate, ObjectReference};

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

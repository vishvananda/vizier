//! Noncopiable keyword grants from completed Magic rules procedures.
use super::{CurrentCharacteristics, suspect};
use crate::state::{
    MagicState, RIOT_HASTE_DESIGNATION, Timestamp, TypedValue, keyword_counter_stamps,
};
use std::cmp::Reverse;
use vizier_content_magic::{DefinitionCatalog, GrantedKeyword};
use vizier_core::ObjectId;

pub(super) struct Pending {
    suspect: Option<Timestamp>,
    riot: Option<Timestamp>,
    counter_grants: Vec<(Timestamp, GrantedKeyword)>,
}
impl Pending {
    pub(super) fn new(state: &MagicState, object: ObjectId) -> Self {
        let mut counter_grants = state
            .objects()
            .get(object)
            .and_then(|state| state.keyword_counter_stamps.as_deref())
            .map_or_else(Vec::new, |stamps| {
                stamps
                    .iter()
                    .filter_map(|(&kind, &time)| {
                        keyword_counter_stamps::keyword(kind).map(|keyword| (time, keyword))
                    })
                    .collect()
            });
        counter_grants.sort_unstable_by_key(|(time, _)| Reverse(*time));
        Self {
            suspect: suspect::timestamp(state, object),
            riot: riot_timestamp(state, object),
            counter_grants,
        }
    }
    pub(super) fn grant_before(
        &mut self,
        limit: Option<Timestamp>,
        catalog: &DefinitionCatalog,
        current: &mut CurrentCharacteristics,
    ) {
        suspect::grant_before(&mut self.suspect, limit, catalog, current);
        while let Some(&(timestamp, keyword)) = self.counter_grants.last()
            && limit.is_none_or(|limit| timestamp <= limit)
        {
            self.counter_grants.pop();
            if let Some(keyword) = catalog.registries.keywords.id_for(keyword.oracle_name())
                && let Err(index) = current.keywords.binary_search(&keyword)
            {
                current.keywords.insert(index, keyword);
            }
        }
        if self
            .riot
            .is_some_and(|timestamp| limit.is_none_or(|limit| timestamp <= limit))
        {
            self.riot = None;
            if let Some(haste) = catalog.registries.keywords.id_for("Haste")
                && let Err(index) = current.keywords.binary_search(&haste)
            {
                current.keywords.insert(index, haste);
            }
        }
    }
}
pub(super) fn riot_timestamp(state: &MagicState, object: ObjectId) -> Option<Timestamp> {
    state
        .objects()
        .get(object)?
        .designations
        .iter()
        .find(|d| d.kind == RIOT_HASTE_DESIGNATION && d.value == TypedValue::Bool(true))
        .map(|d| d.created_at)
}

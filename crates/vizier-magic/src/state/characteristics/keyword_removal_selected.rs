//! Scoped removals use the same effective-ability and selector owner as grants.
use super::super::{CharacteristicQuery, matching_static_contributions};
use crate::state::{CurrentCharacteristics, Timestamp};
use std::collections::BTreeMap;
use vizier_content_magic::{KeywordAbilityId, StaticOperation};
use vizier_core::ObjectId;

pub(super) fn collect_keywords(
    query: &CharacteristicQuery<'_>,
    object: ObjectId,
    current: &CurrentCharacteristics,
    removals: &mut BTreeMap<KeywordAbilityId, Timestamp>,
    grants: &mut BTreeMap<KeywordAbilityId, Timestamp>,
) {
    let Ok(contributions) =
        matching_static_contributions(query.state, query.catalog, query.rules, object, current)
    else {
        return;
    };
    let mut reference = CharacteristicQuery::reference(query.state, query.catalog, query.rules);
    for contribution in contributions {
        let Some(keyword) = contribution.selected_keyword else {
            continue;
        };
        let changes = match contribution.operation {
            StaticOperation::RemoveSelectedKeyword(_) => &mut *removals,
            _ => &mut *grants,
        };
        if !contribution
            .condition_holds(&mut reference)
            .unwrap_or(false)
        {
            continue;
        }
        let timestamp = contribution.timestamp;
        changes
            .entry(keyword)
            .and_modify(|old| *old = (*old).max(timestamp))
            .or_insert(timestamp);
    }
}

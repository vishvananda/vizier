//! Scoped removals use the same effective-ability and selector owner as grants.
use super::super::{CharacteristicQuery, matching_static_contributions};
use crate::state::{CurrentCharacteristics, Timestamp};
use std::collections::BTreeMap;
use vizier_content_magic::{DefinitionCatalog, GrantedKeyword, KeywordAbilityId, StaticOperation};
use vizier_core::ObjectId;
use vizier_rules::ProhibitedAct;

/// The largest runtime tag of a "hexproof from" keyword.
const HEXPROOF_FROM_DESCRIBED: i64 = 42;

/// The keywords that a rule about one keyword covers. "Hexproof" also covers
/// each "hexproof from" (rule 702.11e).
fn family(catalog: &DefinitionCatalog, tag: u8) -> impl Iterator<Item = KeywordAbilityId> + '_ {
    let named = GrantedKeyword::from_runtime_tag(i64::from(tag));
    let variants = named.filter(|keyword| *keyword == GrantedKeyword::Hexproof);
    named
        .into_iter()
        .chain(variants.into_iter().flat_map(|_| {
            (1..=GrantedKeyword::LAST_TAG.max(HEXPROOF_FROM_DESCRIBED))
                .filter_map(GrantedKeyword::from_runtime_tag)
                .filter(|keyword| {
                    matches!(
                        keyword,
                        GrantedKeyword::HexproofFrom(_) | GrantedKeyword::HexproofFromDescribed
                    )
                })
        }))
        .filter_map(|keyword| catalog.registries.keywords.id_for(keyword.oracle_name()))
}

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
        if let StaticOperation::Prohibited(ProhibitedAct::HaveKeyword(banned)) =
            contribution.operation
        {
            if contribution
                .condition_holds(&mut reference)
                .unwrap_or(false)
            {
                // No grant is later than a rule that the object can't have
                // the keyword (rule 613.1f).
                for keyword in family(query.catalog, banned) {
                    removals.insert(keyword, Timestamp(u64::MAX));
                }
            }
            continue;
        }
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

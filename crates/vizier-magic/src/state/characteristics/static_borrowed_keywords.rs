//! "Has flying if a card ... has flying. The same is true for" (rule 613.1f).
//!
//! The contribution's program selects the objects. Each gives the listed
//! keywords that layer 6 leaves it, so a change of its abilities applies
//! first (rule 613.8a), and one that gains keywords in the same way gives
//! those too. A quality stays with its keyword: the types of a landwalk and
//! the abilities of a protection (rules 702.14 and 702.16). Each object is
//! read once.

use vizier_content_magic::{
    AbilityDefId, AbilityDefinition, KeywordAbilityId, StaticContributionValue, StaticOperation,
    StaticRestriction, decode_static_operation, decode_static_restriction, keyword_family,
};
use vizier_core::ObjectId;

use super::{
    CharacteristicError, CharacteristicQuery, CurrentCharacteristics, MatchingStaticContribution,
};

pub(super) fn apply(
    query: &CharacteristicQuery<'_>,
    object: ObjectId,
    current: &mut CurrentCharacteristics,
    source: ObjectId,
    value: Option<StaticContributionValue>,
    families: i64,
) -> Result<bool, CharacteristicError> {
    let catalog = query.catalog;
    let value = value.ok_or(CharacteristicError::UnknownEffectOperation)?;
    let mut changed = false;
    super::static_borrowed::lenders(
        query,
        object,
        (source, value, families),
        |families, theirs| {
            let StaticOperation::GrantKeywordsFromSet { families: theirs } = theirs else {
                return None;
            };
            // All protection holds the protection from a color.
            let with_colors = |families: i64| {
                if families & keyword_family::PROTECTION == 0 {
                    families
                } else {
                    families | keyword_family::PROTECTION_FROM_COLOR
                }
            };
            Some(with_colors(families) & with_colors(*theirs))
        },
        |families, _, lent| {
            let wanted: Vec<KeywordAbilityId> = keyword_family::members(families)
                .filter_map(|keyword| catalog.registries.keywords.id_for(keyword.oracle_name()))
                .collect();
            for keyword in &lent.keywords {
                if wanted.contains(keyword)
                    && let Err(index) = current.keywords.binary_search(keyword)
                {
                    current.keywords.insert(index, *keyword);
                    changed = true;
                }
            }
            if families & keyword_family::LANDWALK != 0 {
                changed |= add_new(&mut current.landwalk_land_types, &lent.landwalk_land_types);
                changed |= add_new(
                    &mut current.landwalk_snow_land_types,
                    &lent.landwalk_snow_land_types,
                );
            }
            let colors_only = families & keyword_family::PROTECTION == 0;
            if families & (keyword_family::PROTECTION | keyword_family::PROTECTION_FROM_COLOR) != 0
            {
                for id in &lent.abilities {
                    let ability = catalog
                        .ability(*id)
                        .ok_or(CharacteristicError::UnknownAbility)?;
                    if protects(query, ability, colors_only) {
                        current.abilities.push(*id);
                        changed = true;
                    }
                }
            }
            Ok(())
        },
    )?;
    current.abilities.sort_unstable();
    Ok(changed)
}

/// The protection abilities that the keyword gains of `object` give it. The
/// protection reader takes abilities, not derived keywords.
pub(super) fn protections(
    query: &mut CharacteristicQuery<'_>,
    object: ObjectId,
    current: &CurrentCharacteristics,
    contributions: &[MatchingStaticContribution<'_>],
) -> Result<Vec<AbilityDefId>, CharacteristicError> {
    let mut lent = current.clone();
    lent.abilities.clear();
    for contribution in contributions {
        let StaticOperation::GrantKeywordsFromSet { families } = contribution.operation else {
            continue;
        };
        let protecting = keyword_family::PROTECTION | keyword_family::PROTECTION_FROM_COLOR;
        if families & protecting == 0 || !contribution.condition_holds(query)? {
            continue;
        }
        apply(
            query,
            object,
            &mut lent,
            contribution.source,
            contribution.value,
            families,
        )?;
    }
    Ok(lent.abilities.to_vec())
}

fn add_new<T: Copy + PartialEq>(held: &mut Vec<T>, added: &[T]) -> bool {
    let before = held.len();
    for item in added {
        if !held.contains(item) {
            held.push(*item);
        }
    }
    held.len() != before
}

/// Whether the ability is one of protection, which the protection reader
/// takes from the abilities of an object.
fn protects(
    query: &CharacteristicQuery<'_>,
    ability: &AbilityDefinition,
    colors_only: bool,
) -> bool {
    ability
        .programs
        .continuous
        .iter()
        .filter_map(|id| query.catalog.program(*id))
        .any(|program| {
            if colors_only {
                return ability.static_contributions.is_empty()
                    && matches!(
                        decode_static_operation(program),
                        Ok(StaticOperation::ProtectionFromColor { .. })
                    );
            }
            matches!(
                decode_static_restriction(program),
                Ok(StaticRestriction::ProtectionFromArtifacts
                    | StaticRestriction::ProtectionFromInstants)
            ) || ability.static_contributions.is_empty()
                && matches!(
                    decode_static_operation(program),
                    Ok(StaticOperation::ProtectionFromObjects { .. }
                        | StaticOperation::ProtectionFromColor { .. }
                        | StaticOperation::ProtectionFromMulticolored { .. }
                        | StaticOperation::ProtectionFromSharedColors { .. })
                )
        })
}

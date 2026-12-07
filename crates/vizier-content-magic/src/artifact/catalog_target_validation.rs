#[path = "catalog_target_teamwork_validation.rs"]
mod teamwork;
#[path = "catalog_target_zone_characteristics.rs"]
mod zone_characteristics;
use super::validation::{
    require_ids, valid_mana_value_expression, validate_canonical_colors, validate_canonical_ids,
    validate_distinct_colors,
};
use super::{AbilityZone, ArtifactError, TargetPredicate};

pub(super) fn validate_target_predicate(
    predicate: &TargetPredicate,
    card_type_count: usize,
    keyword_count: usize,
    subtype_count: usize,
    supertype_count: usize,
) -> Result<(), ArtifactError> {
    validate_target_predicate_order(
        predicate,
        card_type_count,
        keyword_count,
        subtype_count,
        supertype_count,
        true,
    )
}

pub(super) fn validate_target_predicate_preserving_subtype_order(
    predicate: &TargetPredicate,
    card_type_count: usize,
    keyword_count: usize,
    subtype_count: usize,
    supertype_count: usize,
) -> Result<(), ArtifactError> {
    validate_target_predicate_order(
        predicate,
        card_type_count,
        keyword_count,
        subtype_count,
        supertype_count,
        false,
    )
}

fn validate_target_predicate_order(
    predicate: &TargetPredicate,
    card_type_count: usize,
    keyword_count: usize,
    subtype_count: usize,
    supertype_count: usize,
    require_subtype_order: bool,
) -> Result<(), ArtifactError> {
    let (card_types, require_nonempty) = if let Some(types) =
        zone_characteristics::card_types(predicate, subtype_count)
    {
        (types?, false)
    } else {
        match predicate {
            TargetPredicate::OpponentPermanentTypes(card_types)
            | TargetPredicate::PermanentTypes(card_types)
            | TargetPredicate::PermanentEnteredThisTurn { card_types, .. }
            | TargetPredicate::PermanentTypesOtherThanTarget { card_types, .. }
            | TargetPredicate::PermanentTypesOtherThanAttachedObject(card_types)
            | TargetPredicate::ActivatedAbilityFromSourceTypes(card_types)
            | TargetPredicate::PermanentTypeColors { card_types, .. }
            | TargetPredicate::PermanentTypesOrSubtypes { card_types, .. }
            | TargetPredicate::PermanentTypesMatchingTarget {
                matching_types: card_types,
                ..
            }
            | TargetPredicate::GiftConditionalSpellTypes(card_types)
            | TargetPredicate::SpellTypes(card_types)
            | TargetPredicate::SpellCardTypesTargetingSourceControllerPermanent {
                card_types,
                ..
            } => (Some(card_types), true),
            TargetPredicate::SpellTargetingSourceControllerPermanent {
                card_types,
                subtypes,
                ..
            } => {
                if card_types.is_empty() && subtypes.is_empty() {
                    return Err(ArtifactError::InvalidReference);
                }
                validate_spell_targeting_subtypes(subtypes, subtype_count, require_subtype_order)?;
                (Some(card_types), false)
            }
            TargetPredicate::ZoneCards {
                zone,
                card_types,
                required_supertypes,
                required_subtypes,
            } => {
                if !matches!(
                    zone,
                    AbilityZone::Graveyard | AbilityZone::Library | AbilityZone::Hand
                ) || required_supertypes
                    .windows(2)
                    .any(|pair| pair[0].index() >= pair[1].index())
                    || required_subtypes
                        .windows(2)
                        .any(|pair| pair[0].index() >= pair[1].index())
                {
                    return Err(ArtifactError::InvalidReference);
                }
                require_ids(required_supertypes, supertype_count)?;
                require_ids(required_subtypes, subtype_count)?;
                (Some(card_types), false)
            }
            TargetPredicate::TargetPlayerZoneCards {
                zone, card_types, ..
            } => {
                if !matches!(zone, AbilityZone::Graveyard) {
                    return Err(ArtifactError::InvalidReference);
                }
                (Some(card_types), false)
            }
            TargetPredicate::TeamworkConditionalManaValue { types, .. } => (Some(types), true),
            TargetPredicate::ObjectNumericComparison(comparison) => {
                (Some(&comparison.required_types), false)
            }
            TargetPredicate::PermanentWithoutKeyword { required_types, .. } => {
                (Some(required_types), true)
            }
            TargetPredicate::PermanentAttachedToTypes {
                attached_to_types, ..
            }
            | TargetPredicate::PermanentAttachedToTypesByController {
                attached_to_types, ..
            } => (Some(attached_to_types), true),
            _ => (None, false),
        }
    };
    if let Some(card_types) = card_types {
        if (require_nonempty && card_types.is_empty())
            || card_types
                .windows(2)
                .any(|pair| pair[0].index() >= pair[1].index())
        {
            return Err(ArtifactError::InvalidReference);
        }
        require_ids(card_types, card_type_count)?;
    }
    if let TargetPredicate::SpellSubtypes(subtypes) = predicate {
        // Preserve the printed order of alternatives for the cast trigger renderer.
        validate_nonempty_ordered_ids(subtypes, subtype_count, false)?;
    }
    if let TargetPredicate::PermanentSubtypes(subtypes) = predicate {
        validate_nonempty_ordered_ids(subtypes, subtype_count, require_subtype_order)?;
    }
    if let TargetPredicate::PermanentTypesOrSubtypes { subtypes, .. } = predicate {
        validate_nonempty_ordered_ids(subtypes, subtype_count, true)?;
    }
    if let TargetPredicate::PermanentWithoutSubtypes(subtypes)
    | TargetPredicate::ActivePlayerContinuousCreatureWithoutSubtypes(subtypes) = predicate
    {
        validate_nonempty_ordered_ids(subtypes, subtype_count, true)?;
    }
    match predicate {
        TargetPredicate::PermanentAttachedToTypes {
            required_subtypes, ..
        }
        | TargetPredicate::PermanentAttachedToTypesByController {
            required_subtypes, ..
        } => validate_canonical_ids(required_subtypes, subtype_count, true)?,
        _ => {}
    }
    if let TargetPredicate::PermanentWithoutKeyword {
        required_types,
        keyword,
    } = predicate
    {
        validate_canonical_ids(required_types, card_type_count, true)?;
        validate_canonical_ids(std::slice::from_ref(keyword), keyword_count, true)?;
    }
    if let TargetPredicate::PermanentCharacteristics {
        required_types,
        required_supertypes,
        required_subtypes,
        required_keywords,
        required_colors,
        excluded_types,
        excluded_colors,
        excluded_supertypes,
        excluded_subtypes,
        excluded_keywords,
        controller,
        owner,
        nontoken,
        attacking,
        exclude_source,
        comparisons,
    } = predicate
    {
        validate_canonical_ids(required_types, card_type_count, false)?;
        validate_canonical_ids(required_supertypes, supertype_count, false)?;
        validate_canonical_ids(required_subtypes, subtype_count, false)?;
        validate_canonical_ids(required_keywords, keyword_count, false)?;
        if !required_colors.is_empty() {
            validate_canonical_colors(required_colors)?;
        }
        validate_canonical_ids(excluded_types, card_type_count, false)?;
        if !excluded_colors.is_empty() {
            validate_canonical_colors(excluded_colors)?;
        }
        validate_canonical_ids(excluded_supertypes, supertype_count, false)?;
        validate_canonical_ids(excluded_subtypes, subtype_count, false)?;
        validate_canonical_ids(excluded_keywords, keyword_count, false)?;
        if required_types.is_empty()
            && required_supertypes.is_empty()
            && required_subtypes.is_empty()
            && required_keywords.is_empty()
            && required_colors.is_empty()
            && excluded_types.is_empty()
            && excluded_colors.is_empty()
            && excluded_supertypes.is_empty()
            && excluded_subtypes.is_empty()
            && excluded_keywords.is_empty()
            && controller == &crate::TargetControllerRelation::Any
            && owner == &crate::TargetOwnerRelation::Any
            && !nontoken
            && attacking.is_none()
            && !exclude_source
            && comparisons.is_empty()
        {
            return Err(ArtifactError::InvalidReference);
        }
    }
    if let TargetPredicate::ObjectNumericComparison(comparison) = predicate
        && !valid_mana_value_expression(&comparison.operand)
    {
        return Err(ArtifactError::InvalidReference);
    }
    if let TargetPredicate::ObjectNumericComparison(comparison) = predicate
        && matches!(comparison.value, crate::TargetNumericValue::Counter(_))
        && comparison.role != crate::TargetObjectRole::Permanent
    {
        return Err(ArtifactError::InvalidReference);
    }
    teamwork::validate(predicate)?;
    if let TargetPredicate::PermanentColors(colors)
    | TargetPredicate::PermanentTypeColors { colors, .. }
    | TargetPredicate::SpellColors(colors)
    | TargetPredicate::SpellOrPermanentColors(colors)
    | TargetPredicate::SpellOrPermanentColorsConditional(colors)
    | TargetPredicate::SpellOrCreatureColors(colors) = predicate
        && validate_distinct_colors(colors).is_err()
    {
        return Err(ArtifactError::InvalidReference);
    }
    Ok(())
}

fn validate_spell_targeting_subtypes(
    subtypes: &[crate::SubtypeId],
    subtype_count: usize,
    require_subtype_order: bool,
) -> Result<(), ArtifactError> {
    if subtypes
        .windows(2)
        .any(|pair| require_subtype_order && pair[0].index() >= pair[1].index())
    {
        return Err(ArtifactError::InvalidReference);
    }
    require_ids(subtypes, subtype_count)
}

fn validate_nonempty_ordered_ids(
    ids: &[crate::SubtypeId],
    count: usize,
    require_order: bool,
) -> Result<(), ArtifactError> {
    if ids.is_empty()
        || (require_order
            && ids
                .windows(2)
                .any(|pair| pair[0].index() >= pair[1].index()))
    {
        return Err(ArtifactError::InvalidReference);
    }
    require_ids(ids, count)
}

#[cfg(test)]
mod entry_history_tests {
    use super::*;
    use crate::CardTypeId;

    #[test]
    fn entry_history_requires_nonempty_known_canonical_types() {
        let target = |card_types| TargetPredicate::PermanentEnteredThisTurn {
            card_types,
            tokens_only: true,
        };
        assert!(validate_target_predicate(&target(vec![]), 1, 0, 0, 0).is_err());
        assert!(
            validate_target_predicate(&target(vec![CardTypeId::from_index(1)]), 1, 0, 0, 0)
                .is_err()
        );
        assert!(
            validate_target_predicate(&target(vec![CardTypeId::from_index(0)]), 1, 0, 0, 0).is_ok()
        );
    }
}

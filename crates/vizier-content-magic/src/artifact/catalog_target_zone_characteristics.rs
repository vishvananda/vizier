//! Shared validation of source-controller zone-card predicates.
use super::{AbilityZone, ArtifactError, TargetPredicate, validate_canonical_ids};
use crate::CardTypeId;
pub(super) fn card_types(
    predicate: &TargetPredicate,
    subtype_count: usize,
) -> Option<Result<Option<&Vec<CardTypeId>>, ArtifactError>> {
    let (zone, types) = match predicate {
        TargetPredicate::SourceControllerZoneCreatureCardsWithAnySubtype { zone, subtypes }
        | TargetPredicate::SourceControllerZoneCardsWithAnySubtype { zone, subtypes } => {
            if let Err(error) = validate_canonical_ids(subtypes, subtype_count, true) {
                return Some(Err(error));
            }
            (zone, None)
        }
        TargetPredicate::SourceControllerZoneCardsWithTypesAndManaValue {
            zone,
            card_types,
            ..
        }
        | TargetPredicate::SourceControllerZoneCards { zone, card_types }
        | TargetPredicate::SourceControllerZoneCardsWithColors {
            zone, card_types, ..
        } => (zone, Some(card_types)),
        TargetPredicate::SourceControllerZoneCardsWithSubtypesAndManaValue {
            zone,
            card_types,
            required_subtypes,
            ..
        } => {
            if let Err(error) = validate_canonical_ids(required_subtypes, subtype_count, true) {
                return Some(Err(error));
            }
            (zone, Some(card_types))
        }
        _ => return None,
    };
    Some(
        if matches!(zone, AbilityZone::Graveyard | AbilityZone::Library) {
            Ok(types)
        } else {
            Err(ArtifactError::InvalidReference)
        },
    )
}

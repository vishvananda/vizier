//! The parts of a permanent predicate available from a death observation.

use crate::{
    CardTypeId, SubtypeId, TargetControllerRelation, TargetOwnerRelation, TargetPredicate,
};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum NontokenDeathFilter {
    Permanent,
    CardType(CardTypeId),
    Subtype(SubtypeId),
}

#[must_use]
pub fn decode(predicate: &TargetPredicate) -> Option<NontokenDeathFilter> {
    let TargetPredicate::PermanentCharacteristics {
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
        controller: TargetControllerRelation::Any,
        owner: TargetOwnerRelation::Any,
        nontoken: true,
        attacking: None,
        exclude_source: false,
        comparisons,
    } = predicate
    else {
        return None;
    };
    if !required_supertypes.is_empty()
        || !required_keywords.is_empty()
        || !required_colors.is_empty()
        || !excluded_types.is_empty()
        || !excluded_colors.is_empty()
        || !excluded_supertypes.is_empty()
        || !excluded_subtypes.is_empty()
        || !excluded_keywords.is_empty()
        || !comparisons.is_empty()
    {
        return None;
    }
    match (required_types.as_slice(), required_subtypes.as_slice()) {
        ([], []) => Some(NontokenDeathFilter::Permanent),
        ([kind], []) => Some(NontokenDeathFilter::CardType(*kind)),
        ([], [kind]) => Some(NontokenDeathFilter::Subtype(*kind)),
        _ => None,
    }
}

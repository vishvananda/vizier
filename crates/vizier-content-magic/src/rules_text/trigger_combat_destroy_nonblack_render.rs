use crate::{ManaColor, TargetControllerRelation, TargetOwnerRelation, TargetPredicate};

pub(super) fn has_only_black_color_exclusion(predicate: &TargetPredicate) -> bool {
    let TargetPredicate::PermanentCharacteristics {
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
        ..
    } = predicate
    else {
        return false;
    };
    required_supertypes.is_empty()
        && required_subtypes.is_empty()
        && required_keywords.is_empty()
        && required_colors.is_empty()
        && excluded_types.is_empty()
        && excluded_colors.as_slice() == [ManaColor::Black]
        && excluded_supertypes.is_empty()
        && excluded_subtypes.is_empty()
        && excluded_keywords.is_empty()
        && *controller == TargetControllerRelation::Any
        && *owner == TargetOwnerRelation::Any
        && !*nontoken
        && attacking.is_none()
        && !*exclude_source
        && comparisons.is_empty()
}

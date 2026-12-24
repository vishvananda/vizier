use crate::{
    StaticControllerScope, StaticObjectRelation, StaticPermanentEffect, StaticPermanentSelector,
};

pub(super) fn normalize_unrestricted_selector(
    selector: &StaticPermanentSelector,
    effects: &[StaticPermanentEffect],
) -> Result<bool, &'static str> {
    let unrestricted = selector.permanent_types.is_empty()
        && selector.excluded_permanent_types.is_empty()
        && selector.subtypes.is_empty()
        && selector.supertype.is_none()
        && selector.color.is_none()
        && !selector.color_negated
        && selector.controller == StaticControllerScope::Any
        && selector.tapped.is_none()
        && selector.source_tapped.is_none()
        && selector.object_filter.is_none()
        && selector.predicate.is_none()
        && !selector.attacking
        && !selector.blocking
        && selector.object_relation == StaticObjectRelation::Any;
    let chosen_color_effect = effects.iter().any(|effect| {
        matches!(
            effect,
            StaticPermanentEffect::AddSourceChosenColorToAllObjects
        )
    });
    if chosen_color_effect
        && (!unrestricted || effects != [StaticPermanentEffect::AddSourceChosenColorToAllObjects])
    {
        return Err("chosen-color object effect requires the unrestricted object selector");
    }
    Ok(unrestricted
        && (chosen_color_effect
            || matches!(effects, [StaticPermanentEffect::SetColors(colors)] if colors.is_empty())))
}

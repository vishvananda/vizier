use crate::{
    AbilityAst, EffectSpec, ManaColor, PermanentType, StaticControllerScope, StaticObjectRelation,
    StaticPermanentEffect, StaticPermanentSelector,
};

pub(crate) fn source_all_colors() -> (AbilityAst, &'static str, &'static str) {
    selected_colors(
        source_selector(),
        [
            ManaColor::White,
            ManaColor::Blue,
            ManaColor::Black,
            ManaColor::Red,
            ManaColor::Green,
        ]
        .into(),
        "static.source_all_colors",
    )
}

pub(crate) fn all_permanents_colorless() -> (AbilityAst, &'static str, &'static str) {
    selected_colors(
        global_permanent_selector(),
        Vec::new(),
        "static.global_colorless",
    )
}

pub(crate) fn chosen_color_all_objects() -> (AbilityAst, &'static str, &'static str) {
    (
        crate::ability_spec::static_effect_ast(EffectSpec::StaticSelectedPermanentEffects {
            selector: global_permanent_selector(),
            effects: vec![StaticPermanentEffect::AddSourceChosenColorToAllObjects],
        }),
        "static.chosen_color_all_objects",
        "continuous.add_chosen_color",
    )
}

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
        && selector.with_counter.is_none()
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

fn selected_colors(
    selector: StaticPermanentSelector,
    colors: Vec<ManaColor>,
    syntax: &'static str,
) -> (AbilityAst, &'static str, &'static str) {
    (
        crate::ability_spec::static_effect_ast(EffectSpec::StaticSelectedPermanentEffects {
            selector,
            effects: vec![StaticPermanentEffect::SetColors(colors)],
        }),
        syntax,
        "continuous.set_colors",
    )
}

fn global_permanent_selector() -> StaticPermanentSelector {
    selector(Vec::new(), StaticObjectRelation::Any)
}

fn source_selector() -> StaticPermanentSelector {
    selector(Vec::new(), StaticObjectRelation::Source)
}

fn selector(
    permanent_types: Vec<PermanentType>,
    object_relation: StaticObjectRelation,
) -> StaticPermanentSelector {
    StaticPermanentSelector {
        permanent_types,
        excluded_permanent_types: Vec::new(),
        subtypes: Vec::new(),
        supertype: None,
        color: None,
        color_negated: false,
        controller: StaticControllerScope::Any,
        tapped: None,
        source_tapped: None,
        with_counter: None,
        attacking: false,
        blocking: false,
        object_relation,
    }
}

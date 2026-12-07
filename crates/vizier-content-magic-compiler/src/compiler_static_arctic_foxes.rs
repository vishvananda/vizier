use crate::{
    AbilityAst, EffectSpec, StaticControllerScope, StaticObjectRelation, StaticPermanentEffect,
    StaticPermanentSelector,
};

pub(crate) fn snow_land_blocker_power(
    minimum_power: i64,
) -> (AbilityAst, &'static str, &'static str) {
    (
        crate::ability_spec::static_effect_ast(EffectSpec::StaticSelectedPermanentEffects {
            selector: StaticPermanentSelector {
                permanent_types: Vec::new(),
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
                object_relation: StaticObjectRelation::Source,
            },
            effects: vec![
                StaticPermanentEffect::RestrictBlockersByPowerAtLeastIfDefenderControlsSnowLand {
                    minimum_power,
                },
            ],
        }),
        "static.cant_be_blocked_by_power_at_least_if_defender_controls_snow_land",
        "combat.blocker_power_snow_land_prohibition",
    )
}

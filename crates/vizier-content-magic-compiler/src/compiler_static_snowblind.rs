use crate::{AbilityAst, EffectSpec, StaticPermanentEffect};

pub(crate) fn snow_land_modifier() -> (AbilityAst, &'static str, &'static str) {
    (
        crate::ability_spec::static_effect_ast(EffectSpec::StaticSelectedPermanentEffects {
            selector: crate::compiler_static::attached_creature_selector(Vec::new()),
            effects: vec![StaticPermanentEffect::ModifyPowerToughnessSnowLands],
        }),
        "static.attached_snow_land_power_toughness",
        "continuous.attached_snow_land_power_toughness",
    )
}

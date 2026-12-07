use crate::{AbilityAst, EffectSpec, StaticPermanentEffect};

type CompiledPart = (AbilityAst, &'static str, &'static str);

pub(crate) fn attached_base_power_toughness(
    selector: crate::StaticPermanentSelector,
    power: i64,
    toughness: i64,
) -> CompiledPart {
    (
        crate::ability_spec::static_effect_ast(EffectSpec::StaticSelectedPermanentEffects {
            selector,
            effects: vec![StaticPermanentEffect::SetBasePowerToughness { power, toughness }],
        }),
        "static.selected_permanent_effects",
        "continuous.selected_permanent_effects",
    )
}

#[cfg(test)]
#[path = "compiler_aura_continuous_tests.rs"]
pub(crate) mod tests;

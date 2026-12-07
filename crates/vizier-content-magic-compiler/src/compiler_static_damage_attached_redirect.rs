//! Redirect damage between the Aura controller and the enchanted creature.
use crate::{
    AbilityAst, EffectSpec, StaticDamageCondition, StaticDamageOutcome, StaticDamageRecipient,
    StaticDamageSource,
};

pub(crate) fn redirect(
    recipient: StaticDamageRecipient,
    outcome: StaticDamageOutcome,
) -> (AbilityAst, &'static str, &'static str) {
    (
        crate::ability_spec::static_effect_ast(EffectSpec::StaticDamageInterception {
            source: StaticDamageSource::Any,
            recipient,
            condition: StaticDamageCondition::Always,
            outcome,
        }),
        "static.damage_interception",
        "damage.static_interception",
    )
}

#[cfg(test)]
#[path = "compiler_static_damage_attached_redirect_tests.rs"]
mod tests;

#[cfg(test)]
pub(crate) fn assert_support() {
    tests::generic_aura_damage_redirect_and_attached_scaling_compile_and_render();
    tests::attached_damage_shapes_round_trip();
}

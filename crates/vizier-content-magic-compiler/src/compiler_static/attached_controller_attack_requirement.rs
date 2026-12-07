//! All selected creatures must attack the enchanted creature's controller.
use crate::{AbilityAst, EffectSpec, StaticPermanentEffect};

pub(crate) fn attack_attached_controller(
    selector: crate::StaticPermanentSelector,
) -> (AbilityAst, &'static str, &'static str) {
    (
        crate::ability_spec::static_effect_ast(EffectSpec::StaticSelectedPermanentEffects {
            selector,
            effects: vec![StaticPermanentEffect::RequireAttackAttachedControllerEachCombatIfAble],
        }),
        "static.attached_controller_attack_requirement",
        "combat.attached_controller_attack_requirement",
    )
}

#[cfg(test)]
pub(crate) mod tests {
    pub(crate) fn creatures_must_attack_the_attached_creatures_controller() {
        let compiled = crate::compiler_aura::compile_attached_fixture(
            "creature",
            "All creatures attack enchanted creature's controller each combat if able.",
        );
        assert_eq!(
            compiled.mechanic_id,
            "combat.attached_controller_attack_requirement"
        );
        assert!(matches!(
            compiled.spec.effects.as_slice(),
            [crate::EffectSpec::StaticSelectedPermanentEffects { effects, .. }]
                if effects == &[crate::StaticPermanentEffect::RequireAttackAttachedControllerEachCombatIfAble]
        ));
    }
}

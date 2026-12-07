use crate::ability_spec::activated_effects;
use crate::{AbilityAst, ActivationSpec, EffectSpec};

pub(crate) fn first_strike_payment(
    activation: ActivationSpec,
    amount: i64,
) -> (AbilityAst, &'static str, &'static str) {
    (
        activated_effects(
            activation,
            Vec::new(),
            vec![EffectSpec::CombatTargetPayment {
                full_payment: amount,
                partial_payment: amount,
                unpaid_blockers_gain_first_strike: true,
            }],
            None,
        ),
        "activated.combat_target_first_strike_payment",
        "combat.attacking_without_flying_payment",
    )
}

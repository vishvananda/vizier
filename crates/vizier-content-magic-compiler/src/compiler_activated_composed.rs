//! Typed choice of a targeted permanent’s tapped state.

use crate::AbilityAst;
pub(crate) fn tap_state_choice(
    activation: crate::ActivationSpec,
    target: crate::TargetSpecPredicate,
) -> (AbilityAst, &'static str, &'static str) {
    (
        crate::ability_spec::activated_effects(
            activation,
            vec![crate::ability_spec::one(target)],
            vec![crate::EffectSpec::ChooseTappedState {
                recipient: crate::EffectRecipient::Target,
            }],
            None,
        ),
        "activated.targeted_tap_state_choice",
        "permanent.choose_tapped_state",
    )
}

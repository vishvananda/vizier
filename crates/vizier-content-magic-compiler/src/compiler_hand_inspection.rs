use crate::{AbilityAst, EffectSpec, TargetSpecPredicate};

pub(crate) fn look_at_target_hand() -> (AbilityAst, &'static str, &'static str) {
    (
        crate::ability_spec::spell_effects(
            vec![crate::ability_spec::one(TargetSpecPredicate::Player)],
            vec![EffectSpec::Inspect(crate::InspectionSubject::TargetHand {
                random_card: false,
            })],
            None,
        ),
        "spell.look_at_target_hand",
        "knowledge.inspect_hand",
    )
}

pub(crate) fn activated(
    activation: crate::ActivationSpec,
) -> (AbilityAst, &'static str, &'static str) {
    (
        crate::ability_spec::activated_effects(
            activation,
            vec![crate::ability_spec::one(TargetSpecPredicate::Player)],
            vec![EffectSpec::Inspect(crate::InspectionSubject::TargetHand {
                random_card: false,
            })],
            None,
        ),
        "activated.look_at_target_hand",
        "knowledge.inspect_hand",
    )
}

#[cfg(test)]
pub(crate) mod tests;

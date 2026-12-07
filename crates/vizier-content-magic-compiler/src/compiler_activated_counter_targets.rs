//! A chosen number of targets shares X with an announcement counter cost.
use crate::{AbilityAst, AdditionalCostSpec, EffectRecipient, EffectSpec, TargetSpecPredicate};

pub(crate) fn tap_with_removed_counters(
    activation: crate::ActivationSpec,
    additional: AdditionalCostSpec,
    kind: crate::PermanentType,
) -> (AbilityAst, &'static str, &'static str) {
    (
        AbilityAst::ActivatedEffects {
            activation,
            additional_costs: vec![additional],
            targets: vec![crate::ability_spec::chosen_x(
                TargetSpecPredicate::PermanentTypes(vec![kind]),
            )],
            mode_choice: None,
            effects: vec![EffectSpec::SetTapped {
                tapped: true,
                recipient: EffectRecipient::Target,
            }],
            duration: None,
        },
        "activated.remove_source_counters_tap_x",
        "permanent.set_tapped",
    )
}

#[cfg(test)]
#[path = "compiler_activated_counter_targets/tests.rs"]
pub(crate) mod tests;

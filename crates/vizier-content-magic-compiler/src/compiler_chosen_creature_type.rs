//! Creature-type replacement is a scalar choice followed by a layer-four effect.
use crate::ability_spec::{ChosenValueUse, ValueChoiceSpec, activated_effects};
use crate::{AbilityAst, EffectDuration, EffectRecipient, EffectSpec};
use vizier_rules::ScalarChoiceKind;

pub(super) fn choice() -> ValueChoiceSpec {
    ValueChoiceSpec {
        domain: ScalarChoiceKind::CreatureType,
        chooser: EffectRecipient::AbilityController,
        use_value: ChosenValueUse::SetSourceCreatureType,
        optional: false,
    }
}

pub(crate) fn attached_choice() -> ValueChoiceSpec {
    ValueChoiceSpec {
        use_value: ChosenValueUse::SetAttachedCreatureType,
        ..choice()
    }
}

pub(crate) fn activation(
    activation: crate::ActivationSpec,
    additional_costs: Vec<crate::AdditionalCostSpec>,
    attached: bool,
) -> (AbilityAst, &'static str, &'static str) {
    let mut ast = activated_effects(
        activation,
        Vec::new(),
        vec![EffectSpec::ScalarValueChoice(if attached {
            attached_choice()
        } else {
            choice()
        })],
        Some(EffectDuration::UntilEndOfTurn),
    );
    if let AbilityAst::ActivatedEffects {
        additional_costs: costs,
        ..
    } = &mut ast
    {
        *costs = additional_costs;
    }
    (
        ast,
        if attached {
            "activated.attached_chosen_creature_type"
        } else {
            "activated.chosen_creature_type"
        },
        "continuous.chosen_creature_type",
    )
}

#[cfg(test)]
#[path = "compiler_chosen_creature_type_tests.rs"]
pub(crate) mod tests;

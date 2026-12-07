//! Self-directed forms of ordinary temporary continuous effects.
use crate::{AbilityAst, EffectDuration, EffectSpec};

pub(crate) fn source_effect(
    activation: crate::ActivationSpec,
    additional_costs: Vec<crate::AdditionalCostSpec>,
    effect: EffectSpec,
    mechanic: &'static str,
) -> (AbilityAst, &'static str, &'static str) {
    (
        AbilityAst::ActivatedEffects {
            activation,
            additional_costs,
            targets: Vec::new(),
            mode_choice: None,
            effects: vec![effect],
            duration: Some(EffectDuration::UntilEndOfTurn),
        },
        "activated.effects",
        mechanic,
    )
}

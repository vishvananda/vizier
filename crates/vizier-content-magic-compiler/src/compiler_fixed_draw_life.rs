//! Describe the activated draw-and-life-loss presentation.
use crate::EffectSpec;

pub(crate) fn activated(
    activation: crate::ActivationSpec,
    additional_costs: Vec<crate::AdditionalCostSpec>,
    effects: Vec<EffectSpec>,
) -> (crate::AbilityAst, &'static str, &'static str) {
    (
        crate::AbilityAst::ActivatedEffects {
            activation,
            additional_costs,
            targets: Vec::new(),
            mode_choice: None,
            effects,
            duration: None,
        },
        "activated.controller_draw_then_lose_life",
        "card_flow.fixed_draw_then_lose_life",
    )
}

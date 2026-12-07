//! Compose an activated draw with the existing ordered scry effect.
use crate::{AbilityAst, EffectPrimitive, EffectRecipient, EffectSpec, NumberExpr};

pub(crate) fn draw_then_scry(
    activation: crate::ActivationSpec,
    additional_costs: Vec<crate::AdditionalCostSpec>,
    count: u16,
) -> (AbilityAst, &'static str, &'static str) {
    (
        AbilityAst::ActivatedEffects {
            activation,
            additional_costs,
            targets: Vec::new(),
            mode_choice: None,
            effects: vec![
                EffectSpec::Primitive(EffectPrimitive::Draw {
                    count: NumberExpr::Constant(1),
                    recipient: EffectRecipient::AbilityController,
                }),
                super::scry_effect(count),
            ],
            duration: None,
        },
        "activated.draw_then_scry",
        "zone.draw_then_scry",
    )
}

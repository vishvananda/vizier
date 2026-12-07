//! Compose fixed mana with the source's recorded color using `ProduceResources`.
use crate::{AbilityAst, ManaColor};

pub(crate) fn produce(
    mut activation: crate::ActivationSpec,
    fixed: ManaColor,
) -> (AbilityAst, &'static str, &'static str) {
    activation.mana_ability = true;
    activation.mana_kind_choices = ManaColor::ALL
        .into_iter()
        .chain([ManaColor::Colorless])
        .collect();
    (
        crate::ability_spec::activated_effects(
            activation,
            Vec::new(),
            vec![crate::EffectSpec::Primitive(
                crate::EffectPrimitive::ProduceResources {
                    choices: vec![vec![fixed]],
                    recipient: crate::ResourceRecipient::ActivatingPlayer,
                    stored_kind: Some(crate::ManaKindSource::ChosenColor),
                    dynamic_count: None,
                    validation: false,
                },
            )],
            None,
        ),
        "activated.add_fixed_or_chosen_color_mana",
        "mana.add_fixed_or_chosen_color",
    )
}

#[cfg(test)]
#[path = "compiler_mana_chosen_color_choice_tests.rs"]
pub(crate) mod tests;

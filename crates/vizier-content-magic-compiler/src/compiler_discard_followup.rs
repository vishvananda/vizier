//! Mandatory discard followed by a draw conditional on actually being able to discard.
use crate::{AbilityAst, AbilityKind, EffectSpec};
use vizier_rules::{Program, ProgramKind};

pub(crate) fn discard_then_draw_activation(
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
            effects: vec![EffectSpec::Primitive(
                crate::EffectPrimitive::DiscardOneThenDraw {
                    discard: vizier_content_text::effect::DiscardSelection::OneIfPossible,
                    count: crate::NumberExpr::Constant(i64::from(count)),
                    recipient: crate::EffectRecipient::AbilityController,
                    optional: false,
                },
            )],
            duration: None,
        },
        "activated.discard_then_draw_if_discarded",
        "card_flow.discard_then_draw_if_discarded",
    )
}

pub(super) fn lower(effect: &EffectSpec, kind: AbilityKind) -> Option<Program> {
    let EffectSpec::Primitive(crate::EffectPrimitive::DiscardOneThenDraw {
        discard: vizier_content_text::effect::DiscardSelection::OneIfPossible,
        count: crate::NumberExpr::Constant(count),
        recipient: crate::EffectRecipient::AbilityController,
        optional,
    }) = effect
    else {
        return None;
    };
    let constructor = if *optional {
        vizier_content_magic::optional_discard_followup::program
    } else {
        vizier_content_magic::discard_followup_program
    };
    constructor(
        u16::try_from(*count).ok()?,
        match kind {
            AbilityKind::Activated | AbilityKind::Spell => ProgramKind::Resolution,
            AbilityKind::Triggered => ProgramKind::TriggerResolution,
            AbilityKind::Static => return None,
        },
    )
}

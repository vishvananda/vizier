//! Mandatory discard followed by a draw conditional on actually being able to discard.
use crate::{AbilityKind, EffectSpec};
use vizier_rules::{Program, ProgramKind};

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

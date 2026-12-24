//! Optional entry draws bind the casting predecessor, not the new permanent.
use crate::{EffectPrimitive, EffectRecipient, EffectSpec};
use vizier_rules::Program;

pub(super) fn is_effect(effect: &EffectSpec) -> bool {
    matches!(effect, EffectSpec::ManaColorsSpent { effect } if matches!(effect.as_ref(),
        EffectSpec::Primitive(EffectPrimitive::DrawThenDiscardChosen { only_if_drawn: true, optional: true, .. })))
}

pub(super) fn lower(spec: &crate::AbilitySpec) -> Option<Program> {
    let [EffectSpec::ManaColorsSpent { effect }] = spec.effects.as_slice() else {
        return None;
    };
    let EffectSpec::Primitive(EffectPrimitive::DrawThenDiscardChosen {
        draw_count: 1,
        discard_count,
        recipient: EffectRecipient::AbilityController,
        only_if_drawn: true,
        optional: true,
    }) = effect.as_ref()
    else {
        return None;
    };
    (spec.kind == crate::AbilityKind::Triggered).then_some(())?;
    Some(vizier_content_magic::converge_entry_draw_program::program(
        i64::from(*discard_count),
    ))
}

pub(super) fn hash_effect(hash: &mut vizier_core::CanonicalHasher, effect: &EffectSpec) -> bool {
    let EffectSpec::Primitive(EffectPrimitive::DrawThenDiscardChosen {
        draw_count,
        discard_count,
        recipient,
        optional,
        only_if_drawn,
    }) = effect
    else {
        return false;
    };
    hash.bytes(b"draw-with-conditional-discard-v1");
    hash.u32(u32::from(*draw_count));
    hash.u32(u32::from(*discard_count));
    hash.bool(*only_if_drawn);
    crate::hash::hash_effect_recipient(hash, *recipient);
    hash.bool(*optional);
    true
}

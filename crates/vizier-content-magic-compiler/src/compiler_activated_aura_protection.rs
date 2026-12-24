use crate::{AbilityAst, EffectDuration, EffectRecipient, EffectSpec};

/// A recorded choice belongs to the granting source, not to the recipient.
pub(crate) fn is_chosen_color_grant(spec: &crate::AbilitySpec) -> bool {
    matches!(spec.effects.as_slice(), [EffectSpec::GiveAbility {
        recipient: EffectRecipient::Target,
        granted,
        ..
    }] if matches!(granted.as_ref(), AbilityAst::StaticEffects { effects, .. }
        if effects == &[EffectSpec::StaticProtectionFromColor(vizier_content_magic::PermanentSetColor::SourceChosenColor { slot: 0 })]))
        && spec.duration == Some(EffectDuration::UntilEndOfTurn)
}

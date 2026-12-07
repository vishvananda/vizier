use crate::{AbilityAst, EffectDuration, EffectRecipient, EffectSpec};

pub(crate) fn grant(
    activation: crate::ActivationSpec,
    predicate: crate::TargetSpecPredicate,
) -> (AbilityAst, &'static str, &'static str) {
    let granted = crate::ability_spec::static_effect_ast(EffectSpec::StaticProtectionFromColor(
        vizier_content_magic::PermanentSetColor::SourceChosenColor { slot: 0 },
    ));
    (
        crate::ability_spec::activated_effects(
            activation,
            vec![crate::ability_spec::one(predicate)],
            vec![EffectSpec::GiveAbility {
                recipient: EffectRecipient::Target,
                granted: Box::new(granted),
                granted_ability_ordinal: 0,
                granted_syntax: "keyword.protection_from_color",
                granted_mechanic: "protection.from_color",
            }],
            Some(EffectDuration::UntilEndOfTurn),
        ),
        "activated.target_protection_until_end_of_turn",
        "continuous.target_chosen_color_protection_until_end_of_turn",
    )
}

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

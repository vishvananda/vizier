//! Typed tapping and untapping of a target.
use crate::{AbilityAst, EffectRecipient, EffectSpec};

pub(crate) fn spell(
    predicate: crate::TargetSpecPredicate,
    tapped: bool,
) -> (AbilityAst, &'static str, &'static str) {
    (
        crate::ability_spec::spell_effects(
            vec![crate::ability_spec::one(predicate)],
            vec![EffectSpec::SetTapped {
                tapped,
                recipient: EffectRecipient::Target,
            }],
            None,
        ),
        if tapped {
            "spell.target_tap"
        } else {
            "spell.target_untap"
        },
        "permanent.set_tapped",
    )
}

//! Contributions for a conditional transfer of control.
use super::{
    AbilitySpec, EffectRecipient, EffectSpec, Program, captured_controller_contribution,
    target_controller_effect_captures,
};

pub(super) fn conditional_controller_contributions(spec: &AbilitySpec) -> Option<Vec<Program>> {
    let [EffectSpec::SacrificeObjectSet { otherwise, .. }] = spec.effects.as_slice() else {
        return None;
    };
    let [
        EffectSpec::SetTapped {
            tapped: true,
            recipient: EffectRecipient::Source,
        },
        EffectSpec::SetController {
            recipient: EffectRecipient::Target,
            controller: crate::EffectPlayer::Target,
        },
    ] = otherwise.as_slice()
    else {
        return None;
    };
    Some(vec![captured_controller_contribution(
        target_controller_effect_captures(),
    )])
}

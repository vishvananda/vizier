//! Lower the ordered counter, life and draw instructions used by triggered abilities.

use crate::{AbilityKind, AbilitySpec, EffectPrimitive, EffectRecipient, EffectSpec};
use vizier_rules::Program;

pub(crate) fn lower(spec: &AbilitySpec) -> Option<Program> {
    let [
        EffectSpec::Primitive(EffectPrimitive::ChangeObjectCounters {
            optional: false,
            counter: Some(crate::CounterKind::PlusOnePlusOne),
            amount: crate::CounterChangeAmount::Fixed(amount),
            recipient: EffectRecipient::Source,
        }),
        EffectSpec::Primitive(EffectPrimitive::LifeGain {
            recipient: EffectRecipient::AbilityController,
            ..
        }),
        EffectSpec::Primitive(EffectPrimitive::Draw {
            recipient: EffectRecipient::AbilityController,
            ..
        }),
    ] = spec.effects.as_slice()
    else {
        return None;
    };
    if spec.kind != AbilityKind::Triggered
        || *amount <= 0
        || !spec.targets.is_empty()
        || spec.duration.is_some()
    {
        return None;
    }
    crate::compiler_program_sequence::sequence_effects(spec)
}

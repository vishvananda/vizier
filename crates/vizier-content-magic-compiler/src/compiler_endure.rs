//! Magic's vocabulary for the shared counters-or-token effect (CR 701.63).
use crate::{AbilityKind, AbilitySpec, CounterKind, EffectPrimitive, EffectRecipient, EffectSpec};

pub(super) fn endure(amount: u16) -> EffectSpec {
    EffectSpec::Primitive(EffectPrimitive::CountersOrToken {
        recipient: EffectRecipient::Source,
        counter: CounterKind::PlusOnePlusOne,
        amount,
        token: spirit_token(amount),
    })
}

fn spirit_token(amount: u16) -> crate::TokenSpec {
    crate::compiler_token::creature_token(
        "Spirit Token",
        vec![crate::ManaColor::White],
        &["Spirit"],
        i64::from(amount),
        i64::from(amount),
    )
}

pub(crate) fn lower(spec: &AbilitySpec) -> Option<vizier_rules::Program> {
    let [
        EffectSpec::Primitive(EffectPrimitive::CountersOrToken {
            recipient: EffectRecipient::Source,
            counter: CounterKind::PlusOnePlusOne,
            amount,
            token,
        }),
    ] = spec.effects.as_slice()
    else {
        return None;
    };
    if *token != spirit_token(*amount) || !spec.targets.is_empty() {
        return None;
    }
    let kind = match spec.kind {
        AbilityKind::Triggered => vizier_rules::ProgramKind::TriggerResolution,
        AbilityKind::Activated => vizier_rules::ProgramKind::Resolution,
        AbilityKind::Spell | AbilityKind::Static => return None,
    };
    vizier_content_magic::endure_program::program(*amount, kind)
}

pub(crate) fn hash_effect(hash: &mut vizier_core::CanonicalHasher, effect: &EffectSpec) -> bool {
    let EffectSpec::Primitive(EffectPrimitive::CountersOrToken {
        recipient,
        counter,
        amount,
        token,
    }) = effect
    else {
        return false;
    };
    hash.bytes(b"effect.counters-or-token-v1");
    crate::hash::hash_effect_recipient(hash, *recipient);
    hash.i64(counter.runtime_tag());
    crate::hash::hash_token_spec(
        hash,
        &crate::ResolutionNumberExpression::Constant(i64::from(*amount)),
        token,
    );
    true
}

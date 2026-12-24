//! Compose the two kinship choices with the existing typed payoff program.
use crate::{AbilityKind, AbilitySpec, EffectSpec};
use vizier_rules::Program;

pub(crate) fn lower(spec: &AbilitySpec) -> Option<Program> {
    let [EffectSpec::Kinship { effects }] = spec.effects.as_slice() else {
        return None;
    };
    if spec.kind != AbilityKind::Triggered || !spec.targets.is_empty() {
        return None;
    }
    let mut ordinary = spec.clone();
    ordinary.effects.clone_from(effects);
    let payoff = if let [effect] = effects.as_slice() {
        crate::compiler_opponent_card_flow::lower(effect)
            .unwrap_or_else(|| crate::compiler::lower_spec(&ordinary))
    } else {
        crate::compiler::lower_spec(&ordinary)
    };
    crate::oracle_node::compose_inspection(payoff)
}

pub(crate) fn hash_effect(hash: &mut vizier_core::CanonicalHasher, effect: &EffectSpec) -> bool {
    let EffectSpec::Kinship { effects } = effect else {
        return false;
    };
    hash.bytes(b"effect.kinship-v1");
    hash.u64(effects.len().try_into().expect("bounded effects"));
    for child in effects {
        crate::hash::hash_effect_spec(hash, child);
    }
    true
}

#[cfg(test)]
#[path = "compiler_kinship_tests.rs"]
pub(crate) mod tests;

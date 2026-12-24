//! CR 702.55. Keyword execution is independent of its printed payoff.
use crate::{AbilitySpec, EffectSpec};

pub(super) fn lower(spec: &AbilitySpec) -> Option<vizier_rules::Program> {
    (spec.kind == crate::AbilityKind::Triggered && spec.effects == [EffectSpec::Haunt])
        .then(vizier_content_magic::haunt_program::program)
}

pub(super) fn hash_effect(hash: &mut vizier_core::CanonicalHasher, effect: &EffectSpec) -> bool {
    if *effect != EffectSpec::Haunt {
        return false;
    }
    hash.bytes(b"effect.haunt-v1");
    true
}

#[cfg(test)]
#[path = "compiler_haunt_tests.rs"]
pub(crate) mod tests;

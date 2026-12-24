//! Typed exile, concealed pile randomization and cloak instructions.
use crate::EffectSpec;

pub(super) fn hash_effect(hash: &mut vizier_core::CanonicalHasher, effect: &EffectSpec) -> bool {
    match effect {
        EffectSpec::Cloak(crate::ability_spec::CloakSpec::TargetAndLibrary { count, tapped }) => {
            hash.bytes(b"effect.cloak-target-and-library.v1");
            hash.u32(u32::from(*count));
            hash.tag(u8::from(*tapped));
            true
        }
        EffectSpec::Cloak(crate::ability_spec::CloakSpec::DisguiseSubset) => {
            hash.bytes(b"effect.cloak-disguise-subset.v1");
            true
        }
        _ => false,
    }
}

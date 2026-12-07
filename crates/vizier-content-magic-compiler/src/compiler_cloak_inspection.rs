//! Inspect-and-cloak composes a typed private window with the shared partitioner.
use crate::{AbilityAst, EffectSpec, ability_spec::spell_effects};

pub(crate) fn inspected_library_top(look: u16, take: u16) -> AbilityAst {
    spell_effects(
        Vec::new(),
        vec![EffectSpec::Cloak(
            crate::ability_spec::CloakSpec::InspectedLibraryTop { look, take },
        )],
        None,
    )
}

pub(super) fn hash_effect(hash: &mut vizier_core::CanonicalHasher, effect: &EffectSpec) -> bool {
    let EffectSpec::Cloak(crate::ability_spec::CloakSpec::InspectedLibraryTop { look, take }) =
        effect
    else {
        return false;
    };
    hash.bytes(b"effect.cloak-inspected.v1");
    hash.u32(u32::from(*look));
    hash.u32(u32::from(*take));
    true
}

//! Typed exile, concealed pile randomization and cloak instructions.
use crate::{
    AbilityAst, EffectSpec, TargetSpecPredicate,
    ability_spec::{one, spell_effects},
};

pub(crate) fn disguise_subset() -> (AbilityAst, &'static str, &'static str) {
    (
        spell_effects(Vec::new(), vec![disguise_subset_effect()], None),
        "spell.cloak_disguise_subset",
        "cloak",
    )
}

pub(crate) fn disguise_subset_effect() -> EffectSpec {
    EffectSpec::Cloak(crate::ability_spec::CloakSpec::DisguiseSubset)
}

pub(crate) fn force_face_up() -> (AbilityAst, &'static str, &'static str) {
    (
        spell_effects(
            vec![one(TargetSpecPredicate::FaceDownCreature)],
            vec![EffectSpec::TurnSourceFaceUp {
                subject: crate::ability_spec::FaceUpSubject::Target,
            }],
            None,
        ),
        "spell.turn_target_face_up",
        "cloak.turn_face_up",
    )
}

pub(crate) fn target_and_library(
    target: TargetSpecPredicate,
    count: u16,
) -> (AbilityAst, &'static str, &'static str) {
    (
        spell_effects(
            vec![one(target)],
            vec![EffectSpec::Cloak(
                crate::ability_spec::CloakSpec::TargetAndLibrary {
                    count,
                    tapped: true,
                },
            )],
            None,
        ),
        "spell.cloak_target_and_library",
        "cloak",
    )
}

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

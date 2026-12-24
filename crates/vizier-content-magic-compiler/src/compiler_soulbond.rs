//! CR 702.95: one shared, non-targeting ETB pairing program.
use crate::{AbilityKind, AbilitySpec, EffectSpec};
use vizier_rules::Program;

pub(super) fn lower(spec: &AbilitySpec) -> Option<Program> {
    if spec.kind != AbilityKind::Triggered || spec.effects != [EffectSpec::Soulbond] {
        return None;
    }
    Some(vizier_content_magic::soulbond_program::program())
}

pub(super) fn resolution_choice() -> crate::ResolutionObjectChoiceSpec {
    crate::ResolutionObjectChoiceSpec {
        predicate: crate::TargetSpecPredicate::SourceControllerPermanentTypes(vec![
            crate::PermanentType::Creature,
        ]),
        source_player: crate::TriggerPlayer::AbilityController,
        chooser: crate::TriggerPlayer::AbilityController,
        minimum: 0,
        maximum: 1,
        reveal: false,
    }
}

pub(super) fn hash_effect(hash: &mut vizier_core::CanonicalHasher, effect: &EffectSpec) -> bool {
    if *effect != EffectSpec::Soulbond {
        return false;
    }
    hash.bytes(b"effect.soulbond-v1");
    true
}

#[cfg(test)]
#[path = "compiler_soulbond_tests.rs"]
pub(crate) mod tests;

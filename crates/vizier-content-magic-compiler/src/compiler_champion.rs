//! CR 702.72: one parameterized keyword expands into two linked triggers.
use crate::{
    AbilityKind, AbilityLink, AbilityLinkRole, AbilitySpec, EffectRecipient, EffectSpec,
    LinkedExileProcedureKind, TargetSpecPredicate,
};

pub(super) fn resolution_choice(
    predicate: TargetSpecPredicate,
) -> crate::ResolutionObjectChoiceSpec {
    crate::ResolutionObjectChoiceSpec {
        predicate,
        source_player: crate::TriggerPlayer::AbilityController,
        chooser: crate::TriggerPlayer::AbilityController,
        minimum: 0,
        maximum: 1,
        reveal: false,
    }
}

pub(super) fn lower(spec: &AbilitySpec) -> Option<vizier_rules::Program> {
    if spec.kind != AbilityKind::Triggered {
        return None;
    }
    match spec.effects.as_slice() {
        [EffectSpec::Champion(_)] => Some(vizier_content_magic::champion_program::entry()),
        [
            EffectSpec::Primitive(crate::EffectPrimitive::ManageLinkedExile {
                recipient: EffectRecipient::Source,
                kind: LinkedExileProcedureKind::ReturnChampion,
            }),
        ] => Some(vizier_content_magic::champion_program::leave()),
        _ => None,
    }
}

pub(super) fn primary_link(
    spec: &AbilitySpec,
    ability: usize,
    face: usize,
    previous: &[crate::CompiledAbility],
) -> Option<AbilityLink> {
    if is_exiler(spec) {
        return Some(AbilityLink {
            group: u32::try_from(ability).ok()?,
            role: AbilityLinkRole::Exiler,
        });
    }
    if matches!(
        spec.effects.as_slice(),
        [EffectSpec::Primitive(
            crate::EffectPrimitive::ManageLinkedExile {
                kind: LinkedExileProcedureKind::ReturnChampion,
                ..
            }
        )]
    ) {
        let entry = previous.iter().rev().find(|candidate| {
            usize::try_from(candidate.face_index).ok() == Some(face) && is_exiler(&candidate.spec)
        })?;
        return Some(AbilityLink {
            group: entry.link?.group,
            role: AbilityLinkRole::LinkedReference,
        });
    }
    None
}

pub(super) fn hash_effect(hash: &mut vizier_core::CanonicalHasher, effect: &EffectSpec) -> bool {
    let EffectSpec::Champion(predicate) = effect else {
        return false;
    };
    hash.bytes(b"effect.champion-v1");
    crate::hash::target_spec::hash_target_spec_predicate(hash, predicate);
    true
}

#[cfg(test)]
#[path = "compiler_champion_tests.rs"]
mod tests;

#[cfg(test)]
pub(super) fn assert_support() {
    tests::champion_compiles_renders_and_roundtrips_its_linked_triggers();
    tests::champion_refuses_unknown_or_conjunctive_qualifiers();
    tests::champion_decoder_refuses_changed_trigger_or_link_contracts();
}

/// Both champion and targeted linked-exile abilities retain the exiler's identity.
fn is_exiler(spec: &AbilitySpec) -> bool {
    matches!(
        spec.effects.as_slice(),
        [EffectSpec::Champion(_)
            | EffectSpec::Primitive(crate::EffectPrimitive::ManageLinkedExile {
                recipient: EffectRecipient::Target,
                kind: LinkedExileProcedureKind::ExileLinkedTarget,
            })]
    )
}

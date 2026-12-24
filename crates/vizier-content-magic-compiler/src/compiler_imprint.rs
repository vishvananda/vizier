//! Imprint is an ability word; linked exile, rather than the label, supplies
//! the rule. Both abilities share a typed link group on their printed owner.
use crate::{AbilityLink, AbilityLinkRole, EffectSpec};
use vizier_rules::LinkedExileProcedureKind;

pub(super) fn primary_link(
    spec: &crate::AbilitySpec,
    ability: usize,
    face: usize,
    previous: &[crate::CompiledAbility],
) -> Option<AbilityLink> {
    if let Some(link) = crate::compiler_champion::primary_link(spec, ability, face, previous) {
        return Some(link);
    }
    if spec.effects.iter().any(|effect| {
        matches!(
            effect,
            EffectSpec::Primitive(crate::EffectPrimitive::ManageLinkedExile {
                kind: LinkedExileProcedureKind::ImprintTarget,
                ..
            })
        )
    }) {
        return Some(AbilityLink {
            group: u32::try_from(ability).ok()?,
            role: AbilityLinkRole::Exiler,
        });
    }
    if spec.effects
        == [EffectSpec::ActivatedAbilitiesFromCards(
            crate::activated_ability_cards::Source::LinkedExile,
        )]
    {
        let exiler = previous.iter().rev().find(|candidate| {
            usize::try_from(candidate.face_index).ok() == Some(face)
                && candidate
                    .link
                    .is_some_and(|link| link.role == AbilityLinkRole::Exiler)
        })?;
        return Some(AbilityLink {
            group: exiler.link?.group,
            role: AbilityLinkRole::LinkedReference,
        });
    }
    crate::compiler_random::primary_link(spec, ability)
}

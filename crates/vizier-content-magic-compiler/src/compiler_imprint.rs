//! Imprint is an ability word; linked exile, rather than the label, supplies
//! the rule. Both abilities share a typed link group on their printed owner.
use crate::{AbilityAst, AbilityLink, AbilityLinkRole, EffectRecipient, EffectSpec};
use vizier_rules::LinkedExileProcedureKind;

pub(crate) fn exile_artifact_card(
    activation: crate::ActivationSpec,
    additional_costs: Vec<crate::AdditionalCostSpec>,
) -> (AbilityAst, &'static str, &'static str) {
    (
        AbilityAst::ActivatedEffects {
            activation,
            additional_costs,
            targets: vec![crate::ability_spec::one(
                crate::TargetSpecPredicate::ZoneCards {
                    zone: crate::AbilityZone::Graveyard,
                    card_types: vec![crate::PermanentType::Artifact],
                    required_supertypes: Vec::new(),
                    required_subtypes: Vec::new(),
                },
            )],
            mode_choice: None,
            effects: vec![EffectSpec::Primitive(
                crate::EffectPrimitive::ManageLinkedExile {
                    recipient: EffectRecipient::Target,
                    kind: LinkedExileProcedureKind::ImprintTarget,
                },
            )],
            duration: None,
        },
        "activated.imprint_exile_artifact_card",
        "zone.imprint_exile_artifact_card",
    )
}

pub(crate) fn copy_linked_activations() -> (AbilityAst, &'static str, &'static str) {
    (
        crate::ability_spec::static_effect_ast(EffectSpec::ActivatedAbilitiesFromCards(
            crate::activated_ability_cards::Source::LinkedExile,
        )),
        "static.copy_activated_abilities_from_linked_exile",
        "continuous.copy_activated_abilities_from_linked_exile",
    )
}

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

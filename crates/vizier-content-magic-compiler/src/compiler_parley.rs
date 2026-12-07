//! Parley is presentation metadata over a captured counted reveal, reward and draw.
use crate::{
    AbilityAst, AbilityKind, AbilitySpec, EffectPrimitive, EffectRecipient, EffectSpec, ManaColor,
    NumberExpr, TokenSpec,
};
use vizier_rules::{Capability, Program, ProgramKind, RegionKind};

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum RevealReward {
    Token(Box<TokenSpec>),
    ManaAndLife { color: ManaColor, life: u16 },
}

fn reveal_reward_and_draw(reward: RevealReward) -> Vec<EffectSpec> {
    vec![
        EffectSpec::Primitive(EffectPrimitive::CountedTopReveal {
            recipient: EffectRecipient::AllPlayers,
            region: RegionKind::Library,
            excluded_types: vec![crate::PermanentType::Land],
            reward,
        }),
        EffectSpec::Primitive(EffectPrimitive::Draw {
            count: NumberExpr::Constant(1),
            recipient: EffectRecipient::AllPlayers,
        }),
    ]
}

pub(crate) fn source_attack(
    reward: RevealReward,
    labelled: bool,
) -> (AbilityAst, &'static str, &'static str) {
    (
        crate::ability_spec::trigger_ast(attack_trigger(), reveal_reward_and_draw(reward)),
        "card_flow.counted_top_reveal",
        if labelled {
            "parley"
        } else {
            "card_flow.counted_top_reveal"
        },
    )
}

pub(crate) fn activated_reward(
    mut activation: crate::ActivationSpec,
    reward: RevealReward,
    labelled: bool,
) -> (AbilityAst, &'static str, &'static str) {
    // CR 605.1a excludes effects that draw from a library.
    activation.mana_ability = false;
    (
        crate::ability_spec::activated_effects(
            activation,
            Vec::new(),
            reveal_reward_and_draw(reward),
            None,
        ),
        "card_flow.counted_top_reveal",
        if labelled {
            "parley"
        } else {
            "card_flow.counted_top_reveal"
        },
    )
}

fn attack_trigger() -> crate::TriggerSpec {
    crate::TriggerSpec {
        event: crate::TriggerEventKind::AttackersDeclared,
        additional_events: vec![],
        step: None,
        source_tap_condition: crate::SourceTapCondition::Any,
        activation_cost_filter: crate::TriggerActivationCostFilter::Any,
        activation_kind_filter: crate::TriggerActivationKindFilter::Any,
        observation_condition: None,
        intervening_condition: None,
        from_zone: None,
        to_zone: None,
        zone_change_reason: crate::ZoneChangeReasonFilter::Any,
        object_filter: None,
        controller_scope: crate::TriggerControllerScope::Any,
        exclude_source: false,
        subject: crate::TriggerSubject::Source,
        resolution_payment: None,
        resolution_sacrifice: None,
    }
}

pub(super) fn lower(spec: &AbilitySpec) -> Option<Program> {
    let [
        EffectSpec::Primitive(EffectPrimitive::CountedTopReveal {
            recipient: EffectRecipient::AllPlayers,
            region: RegionKind::Library,
            excluded_types,
            reward,
        }),
        EffectSpec::Primitive(EffectPrimitive::Draw {
            count: NumberExpr::Constant(1),
            recipient: EffectRecipient::AllPlayers,
        }),
    ] = spec.effects.as_slice()
    else {
        return None;
    };
    (excluded_types == &[crate::PermanentType::Land] && spec.targets.is_empty()).then_some(())?;
    let kind = match spec.kind {
        AbilityKind::Spell | AbilityKind::Activated => ProgramKind::Resolution,
        AbilityKind::Triggered => ProgramKind::TriggerResolution,
        AbilityKind::Static => return None,
    };
    let mut parameters = vec![];
    let mut capabilities = std::collections::BTreeSet::from([
        Capability::CandidateSelection,
        Capability::RevealProposal,
        Capability::DrawProposal,
    ]);
    let mut operations = vizier_content_magic::counted_reveal::prefix();
    match reward {
        RevealReward::Token(_) => {
            parameters.push(vizier_content_magic::counted_reveal::DEFINITION);
            capabilities.insert(Capability::CreateTokenProposal);
            operations.extend(vizier_content_magic::counted_reveal::token_reward());
        }
        RevealReward::ManaAndLife { color, life } => {
            capabilities.insert(Capability::CoreAction(
                vizier_rules::ActionKind::AddResource,
            ));
            capabilities.insert(Capability::LifeChangeProposal);
            operations.extend(vizier_content_magic::counted_reveal::mana_life_reward(
                *color, *life,
            ));
        }
    }
    parameters.push(vizier_content_magic::counted_reveal::CONTROLLER);
    operations.extend(vizier_content_magic::counted_reveal::suffix());
    Some(Program {
        version: vizier_rules::IR_VERSION,
        continuation_version: vizier_rules::CONTINUATION_VERSION,
        kind,
        parameters,
        captures: vec![],
        required_capabilities: capabilities,
        operations,
    })
}

pub(super) fn hash_effect(hash: &mut vizier_core::CanonicalHasher, effect: &EffectSpec) -> bool {
    let EffectSpec::Primitive(EffectPrimitive::CountedTopReveal {
        recipient,
        region,
        excluded_types,
        reward,
    }) = effect
    else {
        return false;
    };
    crate::semantic_tag::hash_extended_tag(
        hash,
        crate::semantic_tag::objects::EFFECT_COUNTED_TOP_REVEAL,
    );
    crate::hash::hash_effect_recipient(hash, *recipient);
    hash.tag(*region as u8);
    hash.u64(excluded_types.len() as u64);
    for kind in excluded_types {
        hash.tag(*kind as u8);
    }
    match reward {
        RevealReward::Token(token) => {
            crate::semantic_tag::hash_extended_tag(
                hash,
                crate::semantic_tag::objects::COUNTED_REVEAL_TOKEN_REWARD,
            );
            crate::hash::hash_token_spec(
                hash,
                &crate::ResolutionNumberExpression::Constant(1),
                token,
            );
        }
        RevealReward::ManaAndLife { color, life } => {
            crate::semantic_tag::hash_extended_tag(
                hash,
                crate::semantic_tag::objects::COUNTED_REVEAL_MANA_LIFE_REWARD,
            );
            hash.tag(*color as u8);
            hash.u32(u32::from(*life));
        }
    }
    true
}

#[cfg(test)]
#[path = "compiler_parley_tests.rs"]
pub(crate) mod tests;

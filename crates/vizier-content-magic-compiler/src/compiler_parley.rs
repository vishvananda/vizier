//! Parley is presentation metadata over a captured counted reveal, reward and draw.
use crate::{
    AbilityKind, AbilitySpec, EffectPrimitive, EffectRecipient, EffectSpec, ManaColor, NumberExpr,
    TokenSpec,
};
use vizier_rules::{Capability, Program, ProgramKind, RegionKind};

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum RevealReward {
    Token(Box<TokenSpec>),
    ManaAndLife { color: ManaColor, life: u16 },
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
    Some(program(kind, reward))
}

/// A shared reveal supplies the count before any player draws. Both
/// compiler paths must use the same parameter order and reward operation.
pub(crate) fn program(kind: ProgramKind, reward: &RevealReward) -> Program {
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
    Program {
        version: vizier_rules::IR_VERSION,
        continuation_version: vizier_rules::CONTINUATION_VERSION,
        kind,
        parameters,
        captures: vec![],
        required_capabilities: capabilities,
        operations,
    }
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

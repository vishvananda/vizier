//! One typed spell cost reduction, with the printed basis carried as data.
use crate::EffectSpec;
use vizier_rules::{Program, RestrictionKind};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Basis {
    Bargained,
    ControllerAttacked,
    ControlledColors,
    GraveyardCreatures,
    Party,
    TargetsSource,
    TargetsTappedCreature,
}

pub(crate) fn program(amount: u32, basis: Basis) -> Program {
    let restriction = match basis {
        Basis::Bargained => RestrictionKind::SelfSpellCostReductionIfBargained,
        Basis::ControllerAttacked => RestrictionKind::SelfSpellCostReductionIfControllerAttacked,
        Basis::ControlledColors => return vizier_content_magic::vivid::cost(amount),
        Basis::GraveyardCreatures => {
            return vizier_content_magic::static_cost_graveyard::cost(amount);
        }
        Basis::Party => return vizier_content_magic::party::cost(amount),
        Basis::TargetsSource => RestrictionKind::SpellCostReductionWhenTargetingSource,
        Basis::TargetsTappedCreature => {
            RestrictionKind::SelfSpellCostReductionIfTargetsTappedCreature
        }
    };
    crate::compiler_effects::constant_restriction_program(vec![i64::from(amount)], restriction)
}

pub(crate) fn parts(effect: &EffectSpec) -> Option<(u32, Basis)> {
    match effect {
        EffectSpec::SelfSpellCostReductionIfBargained { amount, basis }
        | EffectSpec::SpellCostReduction { amount, basis } => Some((*amount, *basis)),
        _ => None,
    }
}

pub(crate) fn hash_effect(hash: &mut vizier_core::CanonicalHasher, effect: &EffectSpec) -> bool {
    let Some((amount, basis)) = parts(effect) else {
        return false;
    };
    match basis {
        Basis::Bargained => crate::semantic_tag::hash_extended_tag(
            hash,
            crate::semantic_tag::mana::EFFECT_SELF_SPELL_COST_REDUCTION_IF_BARGAINED,
        ),
        Basis::ControllerAttacked => hash.tag(250),
        Basis::ControlledColors => hash.bytes(b"cost.self-per-controlled-color-v1"),
        Basis::GraveyardCreatures => hash.bytes(b"cost.self-per-graveyard-creature-v1"),
        Basis::Party => hash.bytes(b"cost.self-per-party-creature-v1"),
        Basis::TargetsSource => hash.tag(248),
        Basis::TargetsTappedCreature => hash.bytes(b"cost.self-if-targets-tapped-creature-v1"),
    }
    hash.u32(amount);
    true
}

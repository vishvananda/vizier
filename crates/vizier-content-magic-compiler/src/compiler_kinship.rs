//! Compose the two kinship choices with the existing typed payoff program.
use crate::{AbilityKind, AbilitySpec, EffectSpec};
use vizier_rules::{ActionKind, Capability, Program, Register, ValueType};

pub(crate) fn lower(spec: &AbilitySpec) -> Option<Program> {
    let [EffectSpec::Kinship { effects }] = spec.effects.as_slice() else {
        return None;
    };
    if spec.kind != AbilityKind::Triggered || !spec.targets.is_empty() {
        return None;
    }
    let mut ordinary = spec.clone();
    ordinary.effects.clone_from(effects);
    let mut payoff = if let [effect] = effects.as_slice() {
        crate::compiler_opponent_card_flow::lower(effect)
            .unwrap_or_else(|| crate::compiler::lower_spec(&ordinary))
    } else {
        crate::compiler::lower_spec(&ordinary)
    };
    let source = Register::new(0, ValueType::Object);
    let player = Register::new(1, ValueType::Player);
    let map = |register: Register| match register.value_type {
        ValueType::Object if payoff.parameters.contains(&register) => source,
        ValueType::Player if payoff.parameters.contains(&register) => player,
        ValueType::Ability if payoff.parameters.contains(&register) => {
            Register::new(10, ValueType::Ability)
        }
        _ => Register::new(register.index + 16, register.value_type),
    };
    if payoff.parameters.iter().any(|r| {
        !matches!(
            r.value_type,
            ValueType::Object | ValueType::Player | ValueType::Ability
        )
    }) {
        return None;
    }
    let mut body = payoff.operations.clone();
    crate::compiler_program_remap::operations(&mut body, &map, 2);
    let mut operations = vizier_content_magic::kinship::prefix();
    operations.extend(body);
    let has_ability = payoff
        .parameters
        .iter()
        .any(|r| r.value_type == ValueType::Ability);
    payoff.parameters = vec![source, player];
    if has_ability {
        payoff
            .parameters
            .push(Register::new(10, ValueType::Ability));
    }
    payoff.kind = vizier_rules::ProgramKind::TriggerResolution;
    payoff.operations = operations;
    payoff.required_capabilities.extend([
        Capability::CandidateSelection,
        Capability::PlayerDecision,
        Capability::StateQuery,
        Capability::RegionQuery,
        Capability::CoreAction(ActionKind::InspectLibraryTop),
        Capability::RevealProposal,
    ]);
    Some(payoff)
}

pub(crate) fn hash_effect(hash: &mut vizier_core::CanonicalHasher, effect: &EffectSpec) -> bool {
    let EffectSpec::Kinship { effects } = effect else {
        return false;
    };
    hash.bytes(b"effect.kinship-v1");
    hash.u64(effects.len().try_into().expect("bounded effects"));
    for child in effects {
        crate::hash::hash_effect_spec(hash, child);
    }
    true
}

#[cfg(test)]
#[path = "compiler_kinship_tests.rs"]
pub(crate) mod tests;

//! Discover is a keyword action, not an intrinsic creature keyword.
use std::collections::BTreeSet;

use crate::{AbilityKind, EffectSpec, NumberExpr, NumberVariable};
use vizier_rules::{ActionKind, Capability, Operation, Program, ProgramKind, Register, ValueType};

pub(super) fn lower_effect(effect: &EffectSpec, kind: AbilityKind) -> Option<Program> {
    let EffectSpec::Discover { limit } = effect else {
        return None;
    };
    let kind = match kind {
        AbilityKind::Spell | AbilityKind::Activated => ProgramKind::Resolution,
        AbilityKind::Triggered => ProgramKind::TriggerResolution,
        AbilityKind::Static => return None,
    };
    let player = Register::new(0, ValueType::Player);
    let count = Register::new(1, ValueType::Int);
    let mut parameters = vec![player];
    let mut operations = Vec::new();
    match limit {
        NumberExpr::Constant(value) if *value >= 0 => operations.push(Operation::ConstInt {
            out: count,
            value: *value,
        }),
        NumberExpr::Variable(NumberVariable::ChosenX) => parameters.push(count),
        _ => return None,
    }
    operations.push(Operation::ApplyAction {
        kind: ActionKind::Discover,
        inputs: vec![player, count],
        continuation_slot: Some(0),
        item_bound: vizier_rules::MAXIMUM_BOUNDED_ITEMS,
    });
    operations.push(Operation::Return);
    Some(Program {
        version: vizier_rules::IR_VERSION,
        continuation_version: vizier_rules::CONTINUATION_VERSION,
        kind,
        parameters,
        captures: Vec::new(),
        required_capabilities: BTreeSet::from([
            Capability::ZoneMoveProposal,
            Capability::PlayerDecision,
            Capability::CandidateSelection,
            Capability::RevealProposal,
            Capability::CoreAction(ActionKind::Discover),
        ]),
        operations,
    })
}

pub(super) fn hash_effect(hash: &mut vizier_core::CanonicalHasher, effect: &EffectSpec) -> bool {
    let EffectSpec::Discover { limit } = effect else {
        return false;
    };
    hash.bytes(b"discover-procedure-v1");
    vizier_content_magic::program_hash::hash_number(hash, Some(limit));
    true
}

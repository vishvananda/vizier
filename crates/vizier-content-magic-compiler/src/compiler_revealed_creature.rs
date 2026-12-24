//! The compound reveal/entry instruction uses the ordinary staged selection owner.
use crate::{AbilityKind, AbilitySpec, EffectSpec, LibraryTopAction};
use vizier_rules::{
    ActionKind, Capability, Operation, Program, ProgramKind, RegionKind, Register, ValueType,
};

pub(crate) fn lower(spec: &AbilitySpec) -> Option<Program> {
    let [
        EffectSpec::LibraryTop(LibraryTopAction::RevealCreatureWithCountersAndHexproof {
            count,
            counters,
        }),
    ] = spec.effects.as_slice()
    else {
        return None;
    };
    if !spec.targets.is_empty() {
        return None;
    }
    let kind = match spec.kind {
        AbilityKind::Spell | AbilityKind::Activated => ProgramKind::Resolution,
        AbilityKind::Triggered => ProgramKind::TriggerResolution,
        AbilityKind::Static => return None,
    };
    program(kind, *count, *counters)
}

pub(crate) fn program(kind: ProgramKind, count: u16, counters: u16) -> Option<Program> {
    if ![count, counters]
        .into_iter()
        .all(|amount| (1..=vizier_rules::MAXIMUM_BOUNDED_ITEMS).contains(&amount))
    {
        return None;
    }
    let player = Register::new(0, ValueType::Player);
    let library = Register::new(1, ValueType::Region);
    let battlefield = Register::new(2, ValueType::Region);
    let look = Register::new(3, ValueType::Int);
    let amount = Register::new(4, ValueType::Int);
    let action = ActionKind::RevealCreatureWithCountersAndHexproof;
    let mut capabilities = action
        .contract()
        .required_capabilities
        .iter()
        .copied()
        .collect::<std::collections::BTreeSet<_>>();
    capabilities.insert(Capability::RegionQuery);
    capabilities.insert(Capability::CoreAction(action));
    Some(Program {
        version: vizier_rules::IR_VERSION,
        continuation_version: vizier_rules::CONTINUATION_VERSION,
        kind,
        parameters: vec![player],
        captures: Vec::new(),
        required_capabilities: capabilities,
        operations: vec![
            Operation::ResolveRegion {
                out: library,
                kind: RegionKind::Library,
                owner: Some(player),
            },
            Operation::ResolveRegion {
                out: battlefield,
                kind: RegionKind::Battlefield,
                owner: None,
            },
            Operation::ConstInt {
                out: look,
                value: i64::from(count),
            },
            Operation::ConstInt {
                out: amount,
                value: i64::from(counters),
            },
            Operation::ApplyAction {
                kind: action,
                inputs: vec![player, library, battlefield, look, amount],
                continuation_slot: Some(0),
                item_bound: vizier_rules::MAXIMUM_BOUNDED_ITEMS,
            },
            Operation::Return,
        ],
    })
}
pub(crate) fn hash_effect(hash: &mut vizier_core::CanonicalHasher, effect: &EffectSpec) -> bool {
    let EffectSpec::LibraryTop(LibraryTopAction::RevealCreatureWithCountersAndHexproof {
        count,
        counters,
    }) = effect
    else {
        return false;
    };
    crate::semantic_tag::hash_extended_tag(
        hash,
        crate::semantic_tag::objects::EFFECT_REVEAL_CREATURE_WITH_COUNTERS_AND_HEXPROOF,
    );
    hash.u32(u32::from(*count));
    hash.u32(u32::from(*counters));
    true
}

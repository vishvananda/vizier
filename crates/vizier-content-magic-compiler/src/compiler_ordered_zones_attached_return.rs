use std::collections::BTreeSet;

use vizier_rules::{
    CONTINUATION_VERSION, Capability, IR_VERSION, Operation, Program, ProgramKind, ProposalKind,
    QueryKind, RegionKind, Register, ValueType,
};

use crate::{AbilitySpec, EffectPrimitive, EffectSpec, ZoneMoveDestination};

pub(super) fn lower_effects(spec: &AbilitySpec) -> Option<Program> {
    if spec.kind != crate::AbilityKind::Activated
        || !spec.targets.is_empty()
        || spec.effects.as_slice()
            != [EffectSpec::Primitive(EffectPrimitive::MoveAttachedObject {
                policy: crate::MagicAttachedMovementPolicy {
                    tapped: false,
                    shuffle_library: false,
                },
                destination: ZoneMoveDestination::OwnerHand,
            })]
    {
        return None;
    }
    let attached = Register::new(0, ValueType::Target);
    let owner = Register::new(1, ValueType::Player);
    let hand = Register::new(2, ValueType::Region);
    Some(Program {
        version: IR_VERSION,
        continuation_version: CONTINUATION_VERSION,
        kind: ProgramKind::Resolution,
        parameters: vec![attached],
        captures: Vec::new(),
        required_capabilities: BTreeSet::from([
            Capability::OwnerQuery,
            Capability::RegionQuery,
            Capability::ZoneMoveProposal,
        ]),
        operations: vec![
            Operation::Query {
                out: owner,
                kind: QueryKind::Owner,
                inputs: vec![attached],
            },
            Operation::ResolveRegion {
                out: hand,
                kind: RegionKind::Hand,
                owner: Some(owner),
            },
            Operation::ProposeEvent {
                kind: ProposalKind::ZoneMove,
                inputs: vec![attached, hand, owner],
            },
            Operation::Return,
        ],
    })
}

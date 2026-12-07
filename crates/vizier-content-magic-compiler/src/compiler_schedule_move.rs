use std::collections::BTreeSet;

use vizier_rules::{
    CONTINUATION_VERSION, Capability, IR_VERSION, Operation, Program, ProgramKind, QueryKind,
    Register, ValueType,
};

use crate::{ZoneMoveDestination, ZoneMovePlacement};

pub(super) fn linked_source_move_program(destination: ZoneMoveDestination) -> Program {
    let subject = Register::new(0, ValueType::Target);
    let controller = Register::new(1, ValueType::Player);
    let owner = Register::new(2, ValueType::Player);
    let destination_region = Register::new(3, ValueType::Region);
    let (region, owner, mut operations, capabilities) = match destination {
        ZoneMoveDestination::OwnerHand => (
            vizier_rules::RegionKind::Hand,
            Some(owner),
            vec![Operation::Query {
                out: owner,
                kind: QueryKind::Owner,
                inputs: vec![subject],
            }],
            BTreeSet::from([
                Capability::OwnerQuery,
                Capability::RegionQuery,
                Capability::ZoneMoveProposal,
            ]),
        ),
        ZoneMoveDestination::SharedRegion {
            region: vizier_rules::RegionKind::Exile,
            placement: ZoneMovePlacement::Top,
        } => (
            vizier_rules::RegionKind::Exile,
            None,
            Vec::new(),
            BTreeSet::from([Capability::RegionQuery, Capability::ZoneMoveProposal]),
        ),
        _ => unreachable!("scheduled source move destination checked by the plan"),
    };
    operations.extend([
        Operation::ResolveRegion {
            out: destination_region,
            kind: region,
            owner,
        },
        Operation::ProposeEvent {
            kind: vizier_rules::ProposalKind::ZoneMove,
            inputs: vec![subject, destination_region, controller],
        },
        Operation::Return,
    ]);
    Program {
        version: IR_VERSION,
        continuation_version: CONTINUATION_VERSION,
        kind: ProgramKind::TriggerResolution,
        parameters: vec![subject, controller],
        captures: Vec::new(),
        required_capabilities: capabilities,
        operations,
    }
}

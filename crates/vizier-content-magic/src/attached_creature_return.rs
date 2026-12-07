//! Zone-change return for an enchanted creature, including its entry counter.

use std::collections::BTreeSet;
use vizier_rules::{
    Capability, CounterKind, Operation, Program, ProgramKind, ProposalKind, QueryKind, RegionKind,
    Register, ValueType,
};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Destination {
    OwnerHand,
    OwnerBattlefield,
    SourceControllerBattlefield,
}

#[must_use]
pub fn program(destination: Destination, plus_one_counter: bool) -> Program {
    let object = Register::new(0, ValueType::Object);
    let controller = Register::new(1, ValueType::Player);
    let owner = Register::new(2, ValueType::Player);
    let graveyard = Register::new(3, ValueType::Region);
    let eligible = Register::new(4, ValueType::Bool);
    let target = Register::new(5, ValueType::Target);
    let destination_region = Register::new(6, ValueType::Region);
    let (destination_kind, destination_owner, destination_player) = match destination {
        Destination::OwnerHand => (RegionKind::Hand, Some(owner), controller),
        Destination::OwnerBattlefield => (RegionKind::Battlefield, None, owner),
        Destination::SourceControllerBattlefield => (RegionKind::Battlefield, None, controller),
    };
    let capabilities = BTreeSet::from([
        Capability::OwnerQuery,
        Capability::RegionQuery,
        Capability::StateQuery,
        Capability::ZoneMoveProposal,
    ]);
    let on_return = vec![
        Operation::AsTarget {
            out: target,
            input: object,
        },
        Operation::ResolveRegion {
            out: destination_region,
            kind: destination_kind,
            owner: destination_owner,
        },
        Operation::ProposeEvent {
            kind: ProposalKind::ZoneMove,
            inputs: vec![target, destination_region, destination_player],
        },
    ];
    if plus_one_counter {
        return crate::return_with_counter::controlled_program(
            CounterKind::PlusOnePlusOne,
            1,
            destination == Destination::SourceControllerBattlefield,
        );
    }
    Program {
        version: vizier_rules::IR_VERSION,
        continuation_version: vizier_rules::CONTINUATION_VERSION,
        kind: ProgramKind::TriggerResolution,
        parameters: vec![object, controller],
        captures: Vec::new(),
        required_capabilities: capabilities,
        operations: vec![
            Operation::Query {
                out: owner,
                kind: QueryKind::ObjectOwner,
                inputs: vec![object],
            },
            Operation::ResolveRegion {
                out: graveyard,
                kind: RegionKind::Graveyard,
                owner: Some(owner),
            },
            Operation::Query {
                out: eligible,
                kind: QueryKind::ObjectInRegion,
                inputs: vec![object, graveyard],
            },
            Operation::If {
                condition: eligible,
                then_operations: on_return,
                else_operations: Vec::new(),
            },
            Operation::Return,
        ],
    }
}

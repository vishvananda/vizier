//! Optional movement follows exactly one zone change and checks the required region.
use std::collections::BTreeSet;
use vizier_rules::{
    ActionKind, Capability, Operation, Program, ProgramKind, QueryKind, RegionKind, Register,
    ValueType,
};
#[must_use]
pub fn program(origin: RegionKind, destination: RegionKind) -> Program {
    let source = Register::new(0, ValueType::Object);
    let controller = Register::new(1, ValueType::Player);
    let current = Register::new(2, ValueType::Object);
    let origin_region = Register::new(3, ValueType::Region);
    let holds = Register::new(4, ValueType::Bool);
    let target = Register::new(5, ValueType::Target);
    let destination_region = Register::new(6, ValueType::Region);
    Program {
        version: vizier_rules::IR_VERSION,
        continuation_version: vizier_rules::CONTINUATION_VERSION,
        kind: ProgramKind::TriggerResolution,
        parameters: vec![source, controller],
        captures: Vec::new(),
        required_capabilities: BTreeSet::from([
            Capability::StateQuery,
            Capability::RegionQuery,
            Capability::PlayerDecision,
            Capability::CoreAction(ActionKind::MayMoveObject),
        ]),
        operations: vec![
            Operation::Query {
                out: current,
                kind: QueryKind::ImmediateSuccessor,
                inputs: vec![source],
            },
            Operation::ResolveRegion {
                out: origin_region,
                kind: origin,
                owner: Some(controller),
            },
            Operation::Query {
                out: holds,
                kind: QueryKind::ObjectInRegion,
                inputs: vec![current, origin_region],
            },
            Operation::If {
                condition: holds,
                then_operations: vec![
                    Operation::AsTarget {
                        out: target,
                        input: current,
                    },
                    Operation::ResolveRegion {
                        out: destination_region,
                        kind: destination,
                        owner: Some(controller),
                    },
                    Operation::ApplyAction {
                        kind: ActionKind::MayMoveObject,
                        inputs: vec![controller, target, destination_region, controller],
                        continuation_slot: Some(0),
                        item_bound: 1,
                    },
                ],
                else_operations: Vec::new(),
            },
            Operation::Return,
        ],
    }
}

/// Recognize the complete typed optional movement, including its region guard.
#[must_use]
pub fn decode(candidate: &Program) -> Option<(RegionKind, RegionKind)> {
    let Operation::ResolveRegion { kind: origin, .. } = candidate.operations.get(1)? else {
        return None;
    };
    let Operation::If {
        then_operations, ..
    } = candidate.operations.get(3)?
    else {
        return None;
    };
    let Operation::ResolveRegion {
        kind: destination, ..
    } = then_operations.get(1)?
    else {
        return None;
    };
    (*candidate == program(*origin, *destination)).then_some((*origin, *destination))
}

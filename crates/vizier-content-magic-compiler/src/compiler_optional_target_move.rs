//! Lower optional target movement using the existing resumable movement action.
use crate::ZoneMoveDestination;
use std::collections::BTreeSet;
use vizier_rules::{
    ActionKind, CONTINUATION_VERSION, Capability, IR_VERSION, Operation, Program, ProgramKind,
    QueryKind, RegionKind, Register, ValueType,
};

pub(super) fn lower(destination: ZoneMoveDestination) -> Option<Program> {
    if !matches!(
        destination,
        ZoneMoveDestination::OwnerHand | ZoneMoveDestination::SourceControllerBattlefield
    ) {
        return None;
    }
    let target = Register::new(0, ValueType::Target);
    let controller = Register::new(1, ValueType::Player);
    let owner = Register::new(2, ValueType::Player);
    let hand = Register::new(3, ValueType::Region);
    let battlefield = destination == ZoneMoveDestination::SourceControllerBattlefield;
    let mut program = Program {
        version: IR_VERSION,
        continuation_version: CONTINUATION_VERSION,
        kind: ProgramKind::TriggerResolution,
        parameters: vec![target, controller],
        captures: Vec::new(),
        required_capabilities: BTreeSet::from([
            Capability::TargetValidation,
            Capability::OwnerQuery,
            Capability::RegionQuery,
            Capability::PlayerDecision,
            Capability::CoreAction(ActionKind::MayMoveObject),
        ]),
        operations: vec![
            Operation::ValidateTarget {
                target,
                target_spec: 1,
            },
            Operation::Query {
                out: owner,
                kind: QueryKind::Owner,
                inputs: vec![target],
            },
            Operation::ResolveRegion {
                out: hand,
                kind: RegionKind::Hand,
                owner: Some(owner),
            },
            Operation::ApplyAction {
                kind: ActionKind::MayMoveObject,
                inputs: vec![controller, target, hand, owner],
                continuation_slot: Some(0),
                item_bound: 1,
            },
            Operation::Return,
        ],
    };
    if battlefield {
        program
            .required_capabilities
            .remove(&Capability::OwnerQuery);
        program.operations.remove(1);
        program.operations[1] = Operation::ResolveRegion {
            out: hand,
            kind: RegionKind::Battlefield,
            owner: None,
        };
        if let Operation::ApplyAction { inputs, .. } = &mut program.operations[2] {
            inputs[3] = controller;
        }
    }
    Some(program)
}

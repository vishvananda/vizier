use std::collections::BTreeSet;

use crate::{
    CONTINUATION_VERSION, Capability, IR_VERSION, NativeRegistry, Operation, Program, ProgramKind,
    ProposalKind, Register, ValueType, verify,
};

#[test]
fn discard_and_tap_state_proposals_verify_typed_contracts() {
    let object = Register::new(0, ValueType::Object);
    let discard = Program {
        version: IR_VERSION,
        continuation_version: CONTINUATION_VERSION,
        kind: ProgramKind::Resolution,
        parameters: vec![object],
        captures: Vec::new(),
        required_capabilities: BTreeSet::from([Capability::DiscardProposal]),
        operations: vec![
            Operation::ProposeEvent {
                kind: ProposalKind::Discard,
                inputs: vec![object],
            },
            Operation::Return,
        ],
    };
    assert!(verify(&discard, &NativeRegistry::default()).is_ok());

    let target = Register::new(0, ValueType::Target);
    let tapped = Register::new(1, ValueType::Bool);
    let tap_state = Program {
        version: IR_VERSION,
        continuation_version: CONTINUATION_VERSION,
        kind: ProgramKind::Resolution,
        parameters: vec![target],
        captures: Vec::new(),
        required_capabilities: BTreeSet::from([Capability::TapStateProposal]),
        operations: vec![
            Operation::ConstBool {
                out: tapped,
                value: true,
            },
            Operation::ProposeEvent {
                kind: ProposalKind::TapState,
                inputs: vec![target, tapped],
            },
            Operation::Return,
        ],
    };
    assert!(verify(&tap_state, &NativeRegistry::default()).is_ok());
}

#[test]
fn conditional_zone_move_verifies_only_bounded_resolution_proposals() {
    let target = Register::new(0, ValueType::Target);
    let region = Register::new(1, ValueType::Region);
    let player = Register::new(2, ValueType::Player);
    let count = Register::new(3, ValueType::Int);
    let mut program = Program {
        version: IR_VERSION,
        continuation_version: CONTINUATION_VERSION,
        kind: ProgramKind::Resolution,
        parameters: vec![target, region, player],
        captures: Vec::new(),
        required_capabilities: BTreeSet::from([
            Capability::ZoneMoveProposal,
            Capability::DrawProposal,
        ]),
        operations: vec![
            Operation::ProposeZoneMoveThen {
                inputs: vec![target, region, player],
                operations: vec![
                    Operation::ConstInt {
                        out: count,
                        value: 1,
                    },
                    Operation::ProposeEvent {
                        kind: ProposalKind::Draw,
                        inputs: vec![player, count],
                    },
                ],
            },
            Operation::Return,
        ],
    };
    assert!(verify(&program, &NativeRegistry::default()).is_ok());

    program.kind = ProgramKind::TriggerResolution;
    assert!(verify(&program, &NativeRegistry::default()).is_err());

    program.kind = ProgramKind::Resolution;
    let Operation::ProposeZoneMoveThen { operations, .. } = &mut program.operations[0] else {
        unreachable!("conditional move operation")
    };
    operations.push(Operation::Return);
    assert!(verify(&program, &NativeRegistry::default()).is_err());
}

use std::collections::BTreeSet;

use vizier_rules::{
    CONTINUATION_VERSION, Capability, IR_VERSION, Operation, Program, ProgramKind, ProposalKind,
    QueryKind, Register, ValueType,
};

pub(crate) fn subject_toughness_life_draw_program() -> Program {
    let controller = Register::new(0, ValueType::Player);
    let subject = Register::new(1, ValueType::Object);
    let toughness = Register::new(2, ValueType::Int);
    let zero = Register::new(3, ValueType::Int);
    let amount = Register::new(4, ValueType::Int);
    let mut program = Program {
        version: IR_VERSION,
        continuation_version: CONTINUATION_VERSION,
        kind: ProgramKind::TriggerResolution,
        parameters: vec![controller, subject],
        captures: Vec::new(),
        required_capabilities: BTreeSet::from([
            Capability::StateQuery,
            Capability::LifeChangeProposal,
            Capability::DrawProposal,
        ]),
        operations: vec![
            Operation::Query {
                out: toughness,
                kind: QueryKind::ObjectToughness,
                inputs: vec![subject],
            },
            Operation::ConstInt {
                out: zero,
                value: 0,
            },
            Operation::CheckedSubtractFloorZero {
                out: amount,
                left: toughness,
                right: zero,
            },
            Operation::ProposeEvent {
                kind: ProposalKind::LifeChange,
                inputs: vec![controller, amount],
            },
            Operation::ProposeEvent {
                kind: ProposalKind::Draw,
                inputs: vec![controller, amount],
            },
            Operation::Return,
        ],
    };
    crate::compiler_trigger_controller_binding::bind(&mut program, controller);
    program
}

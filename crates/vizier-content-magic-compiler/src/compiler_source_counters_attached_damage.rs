//! Damage from a counter-bearing Aura granted to its attached creature.

use std::collections::BTreeSet;
use vizier_rules::{
    CONTINUATION_VERSION, Capability, IR_VERSION, Operation, Program, ProgramKind, ProposalKind,
    QueryKind, Register, ValueType,
};

pub(super) fn program(counter: crate::CounterKind, kind: ProgramKind) -> Program {
    let target = Register::new(0, ValueType::Target);
    let aura = Register::new(2, ValueType::Object);
    let counter_kind = Register::new(4, ValueType::Int);
    let amount = Register::new(5, ValueType::Int);
    Program {
        version: IR_VERSION,
        continuation_version: CONTINUATION_VERSION,
        kind,
        parameters: vec![target, aura],
        captures: Vec::new(),
        required_capabilities: BTreeSet::from([
            Capability::TargetValidation,
            Capability::StateQuery,
            Capability::DamageProposal,
        ]),
        operations: vec![
            Operation::ValidateTarget {
                target,
                target_spec: 1,
            },
            Operation::ConstInt {
                out: counter_kind,
                value: counter.runtime_tag(),
            },
            Operation::Query {
                out: amount,
                kind: QueryKind::ObjectReferenceCounterCount,
                inputs: vec![aura, counter_kind],
            },
            Operation::ProposeEvent {
                kind: ProposalKind::Damage,
                inputs: vec![target, amount],
            },
            Operation::Return,
        ],
    }
}

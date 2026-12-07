//! A placement followed by a read and placement on the same validated target.
use crate::CounterKind;
use vizier_rules::{
    Capability, Operation, Program, ProgramKind, ProposalKind, QueryKind, Register, ValueType,
};

const TARGET: Register = Register::new(0, ValueType::Target);
const KIND: Register = Register::new(1, ValueType::Int);
const SEED: Register = Register::new(2, ValueType::Int);
const CURRENT: Register = Register::new(3, ValueType::Int);
const CAPABILITIES: [Capability; 3] = [
    Capability::TargetValidation,
    Capability::StateQuery,
    Capability::CounterChangeProposal,
];

#[must_use]
pub fn program(counter: CounterKind, seed: u32) -> Program {
    Program {
        version: vizier_rules::IR_VERSION,
        continuation_version: vizier_rules::CONTINUATION_VERSION,
        kind: ProgramKind::Resolution,
        parameters: vec![TARGET],
        captures: Vec::new(),
        required_capabilities: CAPABILITIES.into(),
        operations: vec![
            Operation::ValidateTarget {
                target: TARGET,
                target_spec: 1,
            },
            Operation::ConstInt {
                out: KIND,
                value: counter.runtime_tag(),
            },
            Operation::ConstInt {
                out: SEED,
                value: i64::from(seed),
            },
            Operation::ProposeEvent {
                kind: ProposalKind::CounterChange,
                inputs: vec![TARGET, KIND, SEED],
            },
            Operation::Query {
                out: CURRENT,
                kind: QueryKind::ObjectCounterCount,
                inputs: vec![TARGET, KIND],
            },
            Operation::ProposeEvent {
                kind: ProposalKind::CounterChange,
                inputs: vec![TARGET, KIND, CURRENT],
            },
            Operation::Return,
        ],
    }
}

/// Recognize the ordered read so resolution can stage the first proposal before it.
#[must_use]
pub fn decode(program: &Program) -> Option<(CounterKind, u32)> {
    let [
        Operation::ValidateTarget {
            target: TARGET,
            target_spec: 1,
        },
        Operation::ConstInt {
            out: KIND,
            value: counter,
        },
        Operation::ConstInt {
            out: SEED,
            value: seed,
        },
        Operation::ProposeEvent {
            kind: ProposalKind::CounterChange,
            inputs: placement,
        },
        Operation::Query {
            out: CURRENT,
            kind: QueryKind::ObjectCounterCount,
            inputs: count,
        },
        Operation::ProposeEvent {
            kind: ProposalKind::CounterChange,
            inputs: doubling,
        },
        Operation::Return,
    ] = program.operations.as_slice()
    else {
        return None;
    };
    if placement != &[TARGET, KIND, SEED]
        || count != &[TARGET, KIND]
        || doubling != &[TARGET, KIND, CURRENT]
        || program.kind != ProgramKind::Resolution
        || program.parameters != [TARGET]
        || !program.captures.is_empty()
        || program.required_capabilities.len() != CAPABILITIES.len()
        || !CAPABILITIES
            .iter()
            .all(|capability| program.required_capabilities.contains(capability))
    {
        return None;
    }
    let seed = u32::try_from(*seed).ok().filter(|seed| *seed > 0)?;
    Some((CounterKind::from_runtime_tag(*counter)?, seed))
}

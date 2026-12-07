//! One source-bound random counter placement during trigger resolution.

use vizier_rules::{
    ActionKind, CONTINUATION_VERSION, Capability, IR_VERSION, Operation, Program, ProgramKind,
    RandomMissingCounterKinds, Register, ValueType,
};

#[must_use]
pub fn program(kinds: RandomMissingCounterKinds) -> Program {
    let kind = ActionKind::PlaceRandomMissingCounter;
    let recipient = Register::new(0, ValueType::Object);
    let whitelist = Register::new(1, ValueType::Int);
    Program {
        version: IR_VERSION,
        continuation_version: CONTINUATION_VERSION,
        kind: ProgramKind::TriggerResolution,
        parameters: vec![recipient],
        captures: Vec::new(),
        required_capabilities: [
            Capability::CoreAction(kind),
            Capability::CounterChangeProposal,
            Capability::StateQuery,
        ]
        .into(),
        operations: vec![
            Operation::ConstInt {
                out: whitelist,
                value: kinds.operand(),
            },
            Operation::ApplyAction {
                kind,
                inputs: vec![recipient, whitelist],
                continuation_slot: None,
                item_bound: RandomMissingCounterKinds::MAXIMUM_LEN,
            },
            Operation::Return,
        ],
    }
}

/// Bind this source-only lowering to the resolving incarnation even when the
/// trigger carries another object in its observation.
#[must_use]
pub fn source_parameter(candidate: &Program) -> Option<Register> {
    let [recipient] = candidate.parameters.as_slice() else {
        return None;
    };
    let [
        Operation::ConstInt { out: whitelist, .. },
        Operation::ApplyAction {
            kind: ActionKind::PlaceRandomMissingCounter,
            inputs,
            ..
        },
        Operation::Return,
    ] = candidate.operations.as_slice()
    else {
        return None;
    };
    (candidate.kind == ProgramKind::TriggerResolution
        && candidate.captures.is_empty()
        && recipient.value_type == ValueType::Object
        && inputs.as_slice() == [*recipient, *whitelist])
    .then_some(*recipient)
}

pub(crate) fn decode(candidate: &Program) -> Option<RandomMissingCounterKinds> {
    let Operation::ConstInt { value, .. } = candidate.operations.first()? else {
        return None;
    };
    let kinds = RandomMissingCounterKinds::decode(*value)?;
    (candidate == &program(kinds)).then_some(kinds)
}

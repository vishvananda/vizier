//! Canonical typed source-counter placement program, shared by rendering and optional resolution.
use crate::CounterKind;
use vizier_rules::{Operation, Program, ProgramKind, ProposalKind, QueryKind, ValueType};

/// Decodes a single targeted placement of the source's counter count.
#[must_use]
pub fn decode(program: &Program) -> Option<CounterKind> {
    let [target, source] = program.parameters.as_slice() else {
        return None;
    };
    let [
        Operation::ValidateTarget {
            target: validated,
            target_spec: 1,
        },
        Operation::ConstInt { out: kind, value },
        Operation::Query {
            out: amount,
            kind: QueryKind::ObjectCounterCount,
            inputs: query,
        },
        Operation::ProposeEvent {
            kind: ProposalKind::CounterChange,
            inputs: proposal,
        },
        Operation::Return,
    ] = program.operations.as_slice()
    else {
        return None;
    };
    if program.kind != ProgramKind::TriggerResolution
        || !program.captures.is_empty()
        || target.value_type != ValueType::Target
        || source.value_type != ValueType::Target
        || kind.value_type != ValueType::Int
        || amount.value_type != ValueType::Int
        || target != validated
        || target == source
        || query.as_slice() != [*source, *kind]
        || proposal.as_slice() != [*target, *kind, *amount]
    {
        return None;
    }
    CounterKind::from_runtime_tag(*value)
}

/// Whether this typed counter placement can use the ordinary optional-resolution choice.
#[must_use]
pub fn is_placement(program: &Program) -> bool {
    if decode(program).is_some() {
        return true;
    }
    let [target] = program.parameters.as_slice() else {
        return false;
    };
    let [
        Operation::ValidateTarget {
            target: validated,
            target_spec: 1,
        },
        Operation::ConstInt {
            out: kind,
            value: counter,
        },
        Operation::ConstInt { out: amount, value },
        Operation::ProposeEvent {
            kind: ProposalKind::CounterChange,
            inputs,
        },
        Operation::Return,
    ] = program.operations.as_slice()
    else {
        return false;
    };
    program.kind == ProgramKind::TriggerResolution
        && program.captures.is_empty()
        && target.value_type == ValueType::Target
        && target == validated
        && kind.value_type == ValueType::Int
        && amount.value_type == ValueType::Int
        && inputs.as_slice() == [*target, *kind, *amount]
        && *value >= 0
        && CounterKind::from_runtime_tag(*counter).is_some()
}

/// Decode a fixed, non-targeted source placement independently of its trigger.
#[must_use]
pub fn source_placement(program: &Program) -> Option<(CounterKind, i64)> {
    let [source] = program.parameters.as_slice() else {
        return None;
    };
    let [
        Operation::ConstInt {
            out: amount,
            value: count,
        },
        Operation::ConstInt {
            out: kind,
            value: counter,
        },
        Operation::ProposeEvent {
            kind: ProposalKind::CounterChange,
            inputs,
        },
        Operation::Return,
    ] = program.operations.as_slice()
    else {
        return None;
    };
    (program.kind == ProgramKind::TriggerResolution
        && program.captures.is_empty()
        && source.value_type == ValueType::Target
        && amount.value_type == ValueType::Int
        && kind.value_type == ValueType::Int
        && inputs.as_slice() == [*source, *kind, *amount]
        && *count > 0)
        .then_some(())?;
    Some((CounterKind::from_runtime_tag(*counter)?, *count))
}

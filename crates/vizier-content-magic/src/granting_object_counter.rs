//! The typed operand binding for damage scaled by its granting object's counters.
use vizier_rules::{Operation, Program, ProposalKind, QueryKind, Register, ValueType};

/// The object parameter whose incarnation must be captured when the granted
/// ability is announced. Other counter queries retain their usual source binding.
#[must_use]
pub fn parameter(program: &Program) -> Option<Register> {
    let [target, granting] = program.parameters.as_slice() else {
        return None;
    };
    if target.value_type != ValueType::Target || granting.value_type != ValueType::Object {
        return None;
    }
    let [
        Operation::ValidateTarget {
            target: validated,
            target_spec: 1,
        },
        Operation::ConstInt { out: kind, value },
        Operation::Query {
            out: count,
            kind: QueryKind::ObjectReferenceCounterCount,
            inputs: query,
        },
        Operation::ProposeEvent {
            kind: ProposalKind::Damage,
            inputs: damage,
        },
        Operation::Return,
    ] = program.operations.as_slice()
    else {
        return None;
    };
    (*validated == *target
        && crate::CounterKind::from_runtime_tag(*value).is_some()
        && query.as_slice() == [*granting, *kind]
        && damage.as_slice() == [*target, *count])
    .then_some(*granting)
}

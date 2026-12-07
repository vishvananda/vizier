//! Conversion followed by the ordinary guarded adapt procedure.
use vizier_rules::{ActionKind, Capability, Operation, Program, Register, ValueType};

#[must_use]
pub fn program(amount: i64) -> Option<Program> {
    let mut program = crate::adapt_program::program(amount)?;
    program
        .required_capabilities
        .insert(Capability::CoreAction(ActionKind::TransformObject));
    program.operations.insert(
        0,
        Operation::ApplyAction {
            kind: ActionKind::TransformObject,
            inputs: vec![Register::new(0, ValueType::Target)],
            continuation_slot: None,
            item_bound: 1,
        },
    );
    Some(program)
}

#[must_use]
pub fn decode(candidate: &Program) -> Option<i64> {
    let Operation::ConstInt { value, .. } = candidate.operations.get(5)? else {
        return None;
    };
    (program(*value)?.eq(candidate)).then_some(*value)
}

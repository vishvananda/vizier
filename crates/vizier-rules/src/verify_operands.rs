//! Register and operand typing for verification: how an operation's inputs and
//! outputs must relate to the types a program has already defined.

use std::collections::BTreeMap;

use super::{VerificationError, VerificationErrorKind};
use crate::{ActionContractIr, ProgramAction, ProgramKind, Register, ValueType};

/// Accepts the required operands, a complete alternate signature, or the
/// required operands followed by their whole optional tail.
pub(super) fn require_contract_inputs<A: ProgramAction>(
    inputs: &[Register],
    kind: A,
    contract: &ActionContractIr<A>,
    program_kind: ProgramKind,
    registers: &BTreeMap<u16, ValueType>,
) -> Result<(), VerificationError> {
    let alternate = kind.alternate_inputs(program_kind);
    if !alternate.is_empty()
        && inputs.len() == alternate.len()
        && inputs
            .iter()
            .zip(alternate)
            .all(|(input, expected)| input.value_type == *expected)
    {
        return require_inputs(inputs, alternate, registers);
    }
    let variadic = kind.variadic_inputs();
    if !variadic.is_empty()
        && let Some((required, tail)) = inputs.split_at_checked(contract.inputs.len())
    {
        require_inputs(required, contract.inputs, registers)?;
        for input in tail {
            let expected = variadic
                .iter()
                .find(|expected| **expected == input.value_type)
                .unwrap_or(&variadic[0]);
            require_type(*input, *expected, registers)?;
        }
        return Ok(());
    }
    let optional = kind.optional_inputs();
    if optional.is_empty() || inputs.len() == contract.inputs.len() {
        return require_inputs(inputs, contract.inputs, registers);
    }
    let (required, tail) = inputs
        .split_at_checked(contract.inputs.len())
        .ok_or_else(|| {
            VerificationError::new(
                VerificationErrorKind::ArityMismatch,
                format!(
                    "expected {} or {} inputs, got {}",
                    contract.inputs.len(),
                    contract.inputs.len() + optional.len(),
                    inputs.len()
                ),
            )
        })?;
    require_inputs(required, contract.inputs, registers)?;
    let stated = if kind.optional_tail_may_stop() {
        &optional[..tail.len().min(optional.len())]
    } else {
        optional
    };
    require_inputs(tail, stated, registers)
}

pub(super) fn require_inputs(
    inputs: &[Register],
    expected: &[ValueType],
    registers: &BTreeMap<u16, ValueType>,
) -> Result<(), VerificationError> {
    if inputs.len() != expected.len() {
        return Err(VerificationError::new(
            VerificationErrorKind::ArityMismatch,
            format!("expected {} inputs, got {}", expected.len(), inputs.len()),
        ));
    }
    for (input, expected) in inputs.iter().zip(expected) {
        require_type(*input, *expected, registers)?;
    }
    Ok(())
}

pub(super) fn require_output(
    register: Register,
    expected: ValueType,
    registers: &mut BTreeMap<u16, ValueType>,
) -> Result<(), VerificationError> {
    if register.value_type != expected {
        return Err(VerificationError::new(
            VerificationErrorKind::OutputTypeMismatch,
            format!("r{} must be {expected:?}", register.index),
        ));
    }
    define(registers, register)
}

pub(super) fn define(
    registers: &mut BTreeMap<u16, ValueType>,
    register: Register,
) -> Result<(), VerificationError> {
    if registers
        .insert(register.index, register.value_type)
        .is_some()
    {
        return Err(VerificationError::new(
            VerificationErrorKind::RegisterRedefined,
            format!("r{} is defined more than once", register.index),
        ));
    }
    Ok(())
}

pub(super) fn require_type(
    register: Register,
    expected: ValueType,
    registers: &BTreeMap<u16, ValueType>,
) -> Result<(), VerificationError> {
    match registers.get(&register.index) {
        Some(actual) if *actual == expected && register.value_type == expected => Ok(()),
        Some(actual) => Err(VerificationError::new(
            VerificationErrorKind::RegisterTypeMismatch,
            format!("r{} is {actual:?}, expected {expected:?}", register.index),
        )),
        None => Err(VerificationError::new(
            VerificationErrorKind::UninitializedRegister,
            format!("r{} is not initialized", register.index),
        )),
    }
}

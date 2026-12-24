use vizier_rules::{IntegerDivisionRounding, IntegerFunction, MAXIMUM_PRIME_TEST, Register};

use super::{EvaluationError, EvaluationState, RegisterFile, RuntimeValue};

/// One pure number function. An absent input leaves the result absent.
pub(super) fn function(
    out: Register,
    function: IntegerFunction,
    inputs: &[Register],
    registers: &mut RegisterFile,
    state: &mut EvaluationState,
) -> Result<(), EvaluationError> {
    if inputs
        .iter()
        .any(|input| state.invalid_registers.contains(&input.index))
    {
        state.invalid_registers.insert(out.index);
        return Ok(());
    }
    let int =
        |registers: &RegisterFile, input: usize| super::int_value(registers, inputs[input].index);
    let value = match function {
        IntegerFunction::Power => {
            let base = int(registers, 0)?;
            let exponent =
                u32::try_from(int(registers, 1)?).map_err(|_| EvaluationError::IntegerOverflow)?;
            RuntimeValue::Int(
                base.checked_pow(exponent)
                    .ok_or(EvaluationError::IntegerOverflow)?,
            )
        }
        IntegerFunction::IsPrime => {
            let value = int(registers, 0)?;
            if value > MAXIMUM_PRIME_TEST {
                return Err(EvaluationError::IntegerOverflow);
            }
            RuntimeValue::Bool(is_prime(value))
        }
        IntegerFunction::Choose => {
            let holds = matches!(
                registers.get(inputs[0].index),
                Some(RuntimeValue::Bool(true))
            );
            RuntimeValue::Int(int(registers, if holds { 1 } else { 2 })?)
        }
    };
    registers.insert(out.index, value);
    Ok(())
}

/// Rule 107.1: a prime number is a whole number above one with no divisor but
/// one and itself. `value` is at most [`MAXIMUM_PRIME_TEST`].
fn is_prime(value: i64) -> bool {
    value >= 2
        && (2..=value)
            .take_while(|divisor| divisor * divisor <= value)
            .all(|divisor| value % divisor != 0)
}

pub(super) fn checked_divide(
    dividend: i64,
    divisor: i64,
    rounding: IntegerDivisionRounding,
) -> Result<i64, EvaluationError> {
    if divisor == 0 {
        return Err(EvaluationError::DivisionByZero);
    }
    let quotient = dividend
        .checked_div(divisor)
        .ok_or(EvaluationError::IntegerOverflow)?;
    if rounding == IntegerDivisionRounding::TowardZero {
        return Ok(quotient);
    }
    let remainder = dividend
        .checked_rem(divisor)
        .ok_or(EvaluationError::IntegerOverflow)?;
    if remainder == 0 {
        return Ok(quotient);
    }
    let same_sign = (dividend < 0) == (divisor < 0);
    match rounding {
        IntegerDivisionRounding::TowardZero => {
            unreachable!("toward-zero rounding returned before computing a remainder")
        }
        IntegerDivisionRounding::Floor => {
            if same_sign {
                Ok(quotient)
            } else {
                quotient
                    .checked_sub(1)
                    .ok_or(EvaluationError::IntegerOverflow)
            }
        }
        IntegerDivisionRounding::Ceiling => {
            if same_sign {
                quotient
                    .checked_add(1)
                    .ok_or(EvaluationError::IntegerOverflow)
            } else {
                Ok(quotient)
            }
        }
    }
}

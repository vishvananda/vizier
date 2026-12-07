use vizier_rules::IntegerDivisionRounding;

use super::EvaluationError;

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

//! Fixed typed values and scalar-object collection construction.

use std::collections::BTreeSet;
use vizier_rules::{Operation, Program, Register};

use super::{EvaluationError, RegisterFile, RuntimeValue, object_value};

pub(super) fn evaluate(
    operation: &Operation,
    registers: &mut RegisterFile,
    invalid: &mut BTreeSet<u16>,
) -> Result<(), EvaluationError> {
    let (out, value) = if let Some(literal) = literal_value(operation) {
        literal
    } else if let Operation::AsObjectSet { out, input } = operation {
        if invalid.contains(&input.index) {
            invalid.insert(out.index);
            return Ok(());
        }
        (
            *out,
            RuntimeValue::ObjectSet(vec![object_value(registers, input.index)?.clone()]),
        )
    } else {
        unreachable!("constant or scalar collection operand")
    };
    registers.insert(out.index, value);
    Ok(())
}

/// The same fixed typed value used by execution and public producer proofs.
/// Nonconstant instructions have no literal value.
pub(in crate::game) fn literal_value(operation: &Operation) -> Option<(Register, RuntimeValue)> {
    Some(match operation {
        Operation::ConstInt { out, value } => (*out, RuntimeValue::Int(*value)),
        Operation::ConstBool { out, value } => (*out, RuntimeValue::Bool(*value)),
        Operation::ConstDuration { out, value } => (*out, RuntimeValue::Duration(value.clone())),
        Operation::ConstSubtype { out, value } => (*out, RuntimeValue::Subtype(value.clone())),
        Operation::ConstScheduleBoundary { out, value } => {
            (*out, RuntimeValue::ScheduleBoundary(*value))
        }
        Operation::ConstVoteDomain { out, value } => {
            (*out, RuntimeValue::VoteDomain(value.clone()))
        }
        Operation::ConstEntryValueDomain { out, value } => {
            (*out, RuntimeValue::EntryValueDomain(*value))
        }
        Operation::ConstCapturedRule { out, value } => (*out, RuntimeValue::CapturedRule(*value)),
        Operation::ConstCombatMembership { out, value } => {
            (*out, RuntimeValue::CombatMembership(*value))
        }
        _ => return None,
    })
}

pub(super) fn int_value(program: &Program, register: Register) -> Option<i64> {
    program
        .operations
        .iter()
        .find_map(|operation| match operation {
            Operation::ConstInt { out, value } if *out == register => Some(*value),
            _ => None,
        })
}

pub(super) fn bool_value(program: &Program, register: Register) -> Option<bool> {
    program
        .operations
        .iter()
        .find_map(|operation| match operation {
            Operation::ConstBool { out, value } if *out == register => Some(*value),
            _ => None,
        })
}

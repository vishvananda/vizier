use std::fmt;

use vizier_rules::{Operation, Program, ProgramKind, RestrictionKind};

use crate::ManaKind;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum StaticManaPermission {
    SpendAs {
        actual: ManaKind,
        allowed_as: ManaKind,
    },
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct StaticManaPermissionError;

impl fmt::Display for StaticManaPermissionError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str("invalid static mana permission program")
    }
}

impl std::error::Error for StaticManaPermissionError {}

/// Decodes the canonical program for a verified static mana permission.
///
/// # Errors
///
/// Returns an error unless the program has the registered fixed-arity shape.
pub fn decode_static_mana_permission(
    program: &Program,
) -> Result<StaticManaPermission, StaticManaPermissionError> {
    let [
        Operation::ConstInt {
            out: actual_register,
            value: actual,
        },
        Operation::ConstInt {
            out: allowed_register,
            value: allowed_as,
        },
        Operation::EmitRestriction { kind, inputs },
        Operation::Return,
    ] = program.operations.as_slice()
    else {
        return Err(StaticManaPermissionError);
    };
    if program.kind != ProgramKind::ContinuousContribution
        || !program.parameters.is_empty()
        || !program.captures.is_empty()
        || !program.required_capabilities.is_empty()
        || *kind != RestrictionKind::ManaSpendAs
        || inputs.as_slice() != [*actual_register, *allowed_register]
    {
        return Err(StaticManaPermissionError);
    }
    Ok(StaticManaPermission::SpendAs {
        actual: mana_kind(*actual)?,
        allowed_as: mana_kind(*allowed_as)?,
    })
}

fn mana_kind(value: i64) -> Result<ManaKind, StaticManaPermissionError> {
    crate::mana_kind_from_program_tag(value).ok_or(StaticManaPermissionError)
}

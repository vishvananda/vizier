use std::fmt;

use vizier_rules::{Operation, Program, ProgramKind, RestrictionKind};

use crate::ManaKind;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum StaticManaPermission {
    SpendAs {
        actual: ManaKind,
        allowed_as: ManaKind,
    },
    /// Mana can be spent on the activated abilities of the source as though
    /// it were another.
    OwnAbilities {
        /// The one kind of mana that the permission names, or each kind.
        actual: Option<ManaKind>,
        /// As mana of any type, so also as colorless mana.
        any_type: bool,
        /// Not on a mana ability.
        except_mana: bool,
        /// Only on an ability that a permanent of an opponent has too: the
        /// abilities that the source takes from them.
        borrowed: bool,
        /// Each player may spend so, not the controller alone.
        any_player: bool,
    },
    /// Mana of each kind can be spent as each color, or as each type (rule
    /// 609.4b), by the controller or by every player.
    Any { everyone: bool, types: bool },
}

/// The bits of the second operand of a permission for the source's abilities.
pub const OWN_ABILITY_ANY_TYPE: i64 = 1;
pub const OWN_ABILITY_EXCEPT_MANA: i64 = 2;
pub const OWN_ABILITY_BORROWED: i64 = 4;
pub const OWN_ABILITY_ANY_PLAYER: i64 = 8;
/// The first operand for a permission that names no one kind of mana.
pub const OWN_ABILITY_ANY_MANA: i64 = -1;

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
    if let Some(any) = decode_any(program) {
        return Ok(any);
    }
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
        || inputs.as_slice() != [*actual_register, *allowed_register]
    {
        return Err(StaticManaPermissionError);
    }
    if *kind == RestrictionKind::ManaSpendForOwnAbilities {
        let bits = *allowed_as;
        if !(0..16).contains(&bits) {
            return Err(StaticManaPermissionError);
        }
        return Ok(StaticManaPermission::OwnAbilities {
            actual: (*actual != OWN_ABILITY_ANY_MANA)
                .then(|| mana_kind(*actual))
                .transpose()?,
            any_type: bits & OWN_ABILITY_ANY_TYPE != 0,
            except_mana: bits & OWN_ABILITY_EXCEPT_MANA != 0,
            borrowed: bits & OWN_ABILITY_BORROWED != 0,
            any_player: bits & OWN_ABILITY_ANY_PLAYER != 0,
        });
    }
    if *kind != RestrictionKind::ManaSpendAs {
        return Err(StaticManaPermissionError);
    }
    Ok(StaticManaPermission::SpendAs {
        actual: mana_kind(*actual)?,
        allowed_as: mana_kind(*allowed_as)?,
    })
}

fn decode_any(program: &Program) -> Option<StaticManaPermission> {
    let [
        Operation::ConstInt {
            out: everyone_register,
            value: everyone,
        },
        Operation::ConstInt {
            out: types_register,
            value: types,
        },
        Operation::EmitRestriction {
            kind: RestrictionKind::ManaSpendAsAny,
            inputs,
        },
        Operation::Return,
    ] = program.operations.as_slice()
    else {
        return None;
    };
    if program.kind != ProgramKind::ContinuousContribution
        || !program.parameters.is_empty()
        || !program.captures.is_empty()
        || !program.required_capabilities.is_empty()
        || inputs.as_slice() != [*everyone_register, *types_register]
    {
        return None;
    }
    let flag = |value: i64| match value {
        0 => Some(false),
        1 => Some(true),
        _ => None,
    };
    Some(StaticManaPermission::Any {
        everyone: flag(*everyone)?,
        types: flag(*types)?,
    })
}

fn mana_kind(value: i64) -> Result<ManaKind, StaticManaPermissionError> {
    crate::mana_kind_from_program_tag(value).ok_or(StaticManaPermissionError)
}

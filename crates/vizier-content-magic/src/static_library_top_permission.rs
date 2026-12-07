//! Canonical static permissions for the current top of a player's library.
#![forbid(clippy::wildcard_enum_match_arm)]
use std::fmt;

use vizier_rules::{Operation, Program, ProgramKind, RestrictionKind, ValueType};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum StaticLibraryTopPermission<'a> {
    Look,
    PlayTypes { look: bool, types: u32 },
    Reveal,
    CastSubtype(&'a str),
}

impl StaticLibraryTopPermission<'_> {
    #[must_use]
    pub fn rules_text(self) -> String {
        match self {
            Self::PlayTypes { look, types } => {
                let kinds = [
                    crate::PermanentType::Artifact,
                    crate::PermanentType::Creature,
                    crate::PermanentType::Enchantment,
                    crate::PermanentType::Planeswalker,
                ];
                let spells = kinds
                    .into_iter()
                    .filter(|t| types & u32::from(t.runtime_bit()) != 0)
                    .map(|t| t.oracle_name().to_ascii_lowercase())
                    .collect::<Vec<_>>()
                    .join(" and ");
                let land = types & u32::from(crate::PermanentType::Land.runtime_bit()) != 0;
                let play = match (land, spells.is_empty()) {
                    (true, false) => format!("play lands and cast {spells} spells"),
                    (true, true) => "play lands".to_owned(),
                    (false, false) => format!("cast {spells} spells"),
                    (false, true) => unreachable!("decoder refuses an empty type set"),
                };
                let lead = if look {
                    "You may look at the top card of your library any time, and you may"
                } else {
                    "You may"
                };
                format!("{lead} {play} from the top of your library.")
            }
            Self::Reveal => "Play with the top card of your library revealed.".to_owned(),
            Self::Look => "You may look at the top card of your library any time.".to_owned(),
            Self::CastSubtype(subtype) => {
                format!("You may cast {subtype} spells from the top of your library.")
            }
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct StaticLibraryTopPermissionError;

impl fmt::Display for StaticLibraryTopPermissionError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str("invalid static library-top permission program")
    }
}
impl std::error::Error for StaticLibraryTopPermissionError {}

/// Decode the fixed-arity continuous permission, rejecting extra operands.
///
/// # Errors
/// Returns an error for any noncanonical or noncontinuous program.
pub fn decode_static_library_top_permission(
    program: &Program,
) -> Result<StaticLibraryTopPermission<'_>, StaticLibraryTopPermissionError> {
    if program.kind != ProgramKind::ContinuousContribution
        || !program.parameters.is_empty()
        || !program.captures.is_empty()
        || !program.required_capabilities.is_empty()
    {
        return Err(StaticLibraryTopPermissionError);
    }
    match program.operations.as_slice() {
        [
            Operation::ConstInt {
                out: look_register,
                value: look,
            },
            Operation::ConstInt {
                out: types_register,
                value: types,
            },
            Operation::EmitRestriction {
                kind: RestrictionKind::PlayLibraryTopTypes,
                inputs,
            },
            Operation::Return,
        ] if look_register.value_type == ValueType::Int
            && types_register.value_type == ValueType::Int
            && look_register != types_register
            && inputs.as_slice() == [*look_register, *types_register]
            && matches!(look, 0 | 1)
            && *types > 0
            && *types & !31 == 0 =>
        {
            Ok(StaticLibraryTopPermission::PlayTypes {
                look: *look == 1,
                types: u32::try_from(*types).map_err(|_| StaticLibraryTopPermissionError)?,
            })
        }
        [
            Operation::EmitRestriction {
                kind: RestrictionKind::RevealLibraryTop,
                inputs,
            },
            Operation::Return,
        ] if inputs.is_empty() => Ok(StaticLibraryTopPermission::Reveal),
        [
            Operation::EmitRestriction {
                kind: RestrictionKind::LookAtLibraryTop,
                inputs,
            },
            Operation::Return,
        ] if inputs.is_empty() => Ok(StaticLibraryTopPermission::Look),
        [
            Operation::ConstSubtype { out, value },
            Operation::EmitRestriction {
                kind: RestrictionKind::CastLibraryTopSubtype,
                inputs,
            },
            Operation::Return,
        ] if out.value_type == ValueType::Subtype
            && inputs.as_slice() == [*out]
            && !value.is_empty() =>
        {
            Ok(StaticLibraryTopPermission::CastSubtype(value))
        }
        _ => Err(StaticLibraryTopPermissionError),
    }
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;
    use std::collections::BTreeSet;
    use vizier_rules::{CONTINUATION_VERSION, IR_VERSION, Register};

    pub(crate) fn rejects_malformed_permission_programs() {
        let mut program = Program {
            version: IR_VERSION,
            continuation_version: CONTINUATION_VERSION,
            kind: ProgramKind::ContinuousContribution,
            parameters: vec![],
            captures: vec![],
            required_capabilities: BTreeSet::new(),
            operations: vec![
                Operation::EmitRestriction {
                    kind: RestrictionKind::LookAtLibraryTop,
                    inputs: vec![],
                },
                Operation::Return,
            ],
        };
        assert_eq!(
            decode_static_library_top_permission(&program),
            Ok(StaticLibraryTopPermission::Look)
        );
        program.kind = ProgramKind::Resolution;
        assert!(decode_static_library_top_permission(&program).is_err());
        program.kind = ProgramKind::ContinuousContribution;
        let subtype = Register::new(0, ValueType::Subtype);
        program.operations = vec![
            Operation::ConstSubtype {
                out: subtype,
                value: "Dragon".to_owned(),
            },
            Operation::EmitRestriction {
                kind: RestrictionKind::CastLibraryTopSubtype,
                inputs: vec![subtype],
            },
            Operation::Return,
        ];
        assert_eq!(
            decode_static_library_top_permission(&program),
            Ok(StaticLibraryTopPermission::CastSubtype("Dragon"))
        );
        if let Operation::EmitRestriction { inputs, .. } = &mut program.operations[1] {
            inputs.clear();
        }
        assert!(decode_static_library_top_permission(&program).is_err());
    }
}

use std::fmt;

use vizier_rules::{Operation, Program, ProgramKind, RestrictionKind, ValueType};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum StaticLandPlayPermission {
    Additional(u32),
    /// More land plays for every player, not only for the controller of the
    /// permanent that states it.
    EachPlayerAdditional(u32),
    Unlimited,
    FromGraveyard,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct StaticLandPlayPermissionError;

impl fmt::Display for StaticLandPlayPermissionError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str("invalid static land-play permission program")
    }
}

impl std::error::Error for StaticLandPlayPermissionError {}

/// Decodes the canonical program for a verified static land-play permission.
///
/// # Errors
///
/// Returns an error unless the program has the registered zero-input shape.
pub fn decode_static_land_play_permission(
    program: &Program,
) -> Result<StaticLandPlayPermission, StaticLandPlayPermissionError> {
    if program.kind != ProgramKind::ContinuousContribution
        || !program.parameters.is_empty()
        || !program.captures.is_empty()
        || !program.required_capabilities.is_empty()
    {
        return Err(StaticLandPlayPermissionError);
    }
    match program.operations.as_slice() {
        [
            Operation::EmitRestriction {
                kind: RestrictionKind::PlayLandsFromGraveyard,
                inputs,
            },
            Operation::Return,
        ] if inputs.is_empty() => Ok(StaticLandPlayPermission::FromGraveyard),
        [
            Operation::EmitRestriction {
                kind: RestrictionKind::UnlimitedLandPlays,
                inputs,
            },
            Operation::Return,
        ] if inputs.is_empty() => Ok(StaticLandPlayPermission::Unlimited),
        [
            Operation::ConstInt { out, value },
            Operation::EmitRestriction {
                kind:
                    kind @ (RestrictionKind::AdditionalLandPlays
                    | RestrictionKind::EachPlayerAdditionalLandPlays),
                inputs,
            },
            Operation::Return,
        ] if out.value_type == ValueType::Int && inputs.as_slice() == [*out] => {
            let additional = u32::try_from(*value)
                .ok()
                .filter(|value| *value > 0)
                .ok_or(StaticLandPlayPermissionError)?;
            Ok(if *kind == RestrictionKind::EachPlayerAdditionalLandPlays {
                StaticLandPlayPermission::EachPlayerAdditional(additional)
            } else {
                StaticLandPlayPermission::Additional(additional)
            })
        }
        _ => Err(StaticLandPlayPermissionError),
    }
}

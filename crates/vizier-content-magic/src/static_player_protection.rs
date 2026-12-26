//! Protection of a player from a quality (rule 702.16). "You have
//! protection from ..." gives the controller of the source the quality.

#![forbid(clippy::wildcard_enum_match_arm)]

use vizier_rules::{ObjectPredicate, Operation, Program, ProgramKind, RestrictionKind};

use crate::static_program::object_protection;
use crate::{RuleOperand, StaticOperation, StaticRestriction, StaticRestrictionError};

/// What a player with protection is protected from.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum PlayerProtectionQuality {
    /// Each object that an opponent controls, or owns if it has no
    /// controller (rule 702.16k).
    Opponents,
    /// Each source that satisfies the predicate (rule 702.16a).
    Objects {
        quality: ObjectPredicate,
        operands: Vec<RuleOperand>,
    },
}

/// The restriction of a program that states protection of its controller.
/// `None` is a program of another rule.
pub(crate) fn restriction(
    program: &Program,
) -> Option<Result<StaticRestriction, StaticRestrictionError>> {
    let [
        before @ ..,
        Operation::EmitRestriction {
            kind: RestrictionKind::ControllerHasProtection,
            inputs,
        },
        Operation::Return,
    ] = program.operations.as_slice()
    else {
        return None;
    };
    Some(
        decode(program, before, inputs.is_empty())
            .map(|quality| StaticRestriction::ControllerHasProtection(Box::new(quality))),
    )
}

fn decode(
    program: &Program,
    before: &[Operation],
    no_inputs: bool,
) -> Result<PlayerProtectionQuality, StaticRestrictionError> {
    if !no_inputs
        || program.kind != ProgramKind::ContinuousContribution
        || !program.captures.is_empty()
    {
        return Err(StaticRestrictionError);
    }
    if before.is_empty() {
        return if program.parameters.is_empty() {
            Ok(PlayerProtectionQuality::Opponents)
        } else {
            Err(StaticRestrictionError)
        };
    }
    // The quality has the shape of the protection of a permanent.
    let mut object = program.clone();
    object.operations = before.to_vec();
    object.operations.push(Operation::Return);
    let Ok(Some(operation)) = object_protection::decode(&object) else {
        return Err(StaticRestrictionError);
    };
    let StaticOperation::ProtectionFromObjects { quality, operands } = operation else {
        return Err(StaticRestrictionError);
    };
    Ok(PlayerProtectionQuality::Objects { quality, operands })
}

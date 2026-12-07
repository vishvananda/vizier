//! Validation of typed constants and constant-only metadata.

use std::collections::BTreeMap;

pub(super) fn verify<
    Q: crate::ProgramQuery<A>,
    A: crate::ProgramAction,
    C: crate::ProgramContribution,
>(
    operation: &super::Operation<Q, A, C>,
    registers: &mut BTreeMap<u16, ValueType>,
) -> Result<(u64, Flow), VerificationError> {
    use super::Operation;
    let (out, expected) = match operation {
        Operation::ConstInt { out, .. } => (out, ValueType::Int),
        Operation::ConstBool { out, .. } => (out, ValueType::Bool),
        Operation::ConstDuration { out, value } => {
            return super::verify_duration_constant(*out, value, registers);
        }
        Operation::ConstSubtype { out, value } => {
            return verify_subtype_constant(*out, value, registers);
        }
        Operation::ConstScheduleBoundary { out, .. } => (out, ValueType::ScheduleBoundary),
        Operation::ConstVoteDomain { out, value } => {
            if !value.is_valid() {
                return Err(VerificationError::new(
                    VerificationErrorKind::InvalidSemanticValue,
                    "invalid vote domain",
                ));
            }
            (out, ValueType::VoteDomain)
        }
        Operation::ConstEntryValueDomain { out, .. } => (out, ValueType::EntryValueDomain),
        Operation::ConstCapturedRule { out, .. } => (out, ValueType::CapturedRule),
        Operation::ConstCombatMembership { out, .. } => (out, ValueType::CombatMembership),
        Operation::AsObjectSet { out, input } => {
            super::require_type(*input, ValueType::Object, registers)?;
            (out, ValueType::ObjectSet)
        }
        _ => unreachable!("constant or scalar collection operand"),
    };
    verify_constant(*out, expected, registers)
}

use super::{
    Flow, Register, ValueType, VerificationError, VerificationErrorKind, require_output, work_price,
};

pub(super) fn verify_constant(
    out: Register,
    expected: ValueType,
    registers: &mut BTreeMap<u16, ValueType>,
) -> Result<(u64, Flow), VerificationError> {
    require_output(out, expected, registers)?;
    Ok((work_price::CONSTANT, Flow::Continues))
}

pub(super) fn verify_subtype_constant(
    out: Register,
    value: &str,
    registers: &mut BTreeMap<u16, ValueType>,
) -> Result<(u64, Flow), VerificationError> {
    if value.is_empty()
        || value.len() > 256
        || value.trim() != value
        || value.chars().any(char::is_control)
    {
        return Err(VerificationError::new(
            VerificationErrorKind::InvalidSemanticValue,
            "subtype constants must be nonempty bounded semantic identifiers",
        ));
    }
    verify_constant(out, ValueType::Subtype, registers)
}

pub(super) fn reject_rule_metadata_input(value_type: ValueType) -> Result<(), VerificationError> {
    if matches!(
        value_type,
        ValueType::VoteDomain
            | ValueType::EntryValueDomain
            | ValueType::CapturedRule
            | ValueType::CombatMembership
    ) {
        return Err(VerificationError::new(
            VerificationErrorKind::InvalidSemanticValue,
            "rule metadata must be typed constants, not parameters or captures",
        ));
    }
    Ok(())
}

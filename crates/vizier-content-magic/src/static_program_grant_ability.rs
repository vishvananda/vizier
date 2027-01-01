use vizier_rules::{ContributionKind, Operation, Program, ProgramKind};

use super::{StaticOperation, StaticProgramError};
use crate::continuous_group::grant_recipient;

pub(super) fn decode(program: &Program) -> Result<Option<StaticOperation>, StaticProgramError> {
    if let Some(snapshot) = snapshot(program)? {
        return Ok(Some(snapshot));
    }
    if program.kind != ProgramKind::ContinuousContribution
        || program.operations.len() != 4
        || !matches!(program.operations.last(), Some(Operation::Return))
    {
        return Ok(None);
    }
    let Some(operation) = decode_operations(&program.operations)? else {
        return Ok(None);
    };
    let StaticOperation::GrantAbility {
        only_if_no_rampage,
        independent,
        ..
    } = operation
    else {
        unreachable!()
    };
    if (program.captures.is_empty() && !only_if_no_rampage && !independent)
        || matches!(program.captures.as_slice(), [capture] if grant_recipient(*capture))
    {
        Ok(Some(operation))
    } else {
        Err(StaticProgramError)
    }
}

pub(super) fn decode_operations(
    operations: &[Operation],
) -> Result<Option<StaticOperation>, StaticProgramError> {
    let [
        Operation::ConstInt {
            out: ordinal_register,
            value: ordinal,
        },
        Operation::ConstBool {
            out: condition_register,
            value: only_if_no_rampage,
        },
        Operation::EmitContribution { kind, inputs },
        ..,
    ] = operations
    else {
        return Ok(None);
    };
    if !matches!(
        kind,
        ContributionKind::GrantAbility | ContributionKind::GrantAbilityInstance
    ) {
        return Ok(None);
    }
    let independent = *kind == ContributionKind::GrantAbilityInstance;
    if inputs.as_slice() != [*ordinal_register, *condition_register]
        || ordinal_register.value_type != vizier_rules::ValueType::Int
        || condition_register.value_type != vizier_rules::ValueType::Bool
    {
        return Err(StaticProgramError);
    }
    let ordinal = u32::try_from(*ordinal).map_err(|_| StaticProgramError)?;
    Ok(Some(StaticOperation::GrantAbility {
        ordinal,
        only_if_no_rampage: *only_if_no_rampage,
        independent,
    }))
}

/// A target donates its abilities. A second capture selects who gains them.
fn snapshot(program: &Program) -> Result<Option<StaticOperation>, StaticProgramError> {
    use vizier_rules::{CaptureKind, ValueType};

    let [
        Operation::ConstInt { out: color, value },
        Operation::LoadCapture {
            out: donor,
            capture_tag,
        },
        Operation::EmitContribution {
            kind: ContributionKind::GrantActivatedAbilitiesFromPermanent,
            inputs,
        },
        Operation::Return,
    ] = program.operations.as_slice()
    else {
        return Ok(None);
    };
    let [recipient, lender] = program.captures.as_slice() else {
        return Err(StaticProgramError);
    };
    let mask = u8::try_from(*value).map_err(|_| StaticProgramError)?;
    if program.kind != ProgramKind::ContinuousContribution
        || !program.parameters.is_empty()
        || !program.required_capabilities.is_empty()
        || !grant_recipient(*recipient)
        || lender.kind != CaptureKind::ChosenValue
        || lender.value_type != ValueType::Target
        || lender.tag != *capture_tag
        || recipient.tag == lender.tag
        || crate::continuous_group::continuous_group(lender.tag)
            != crate::continuous_group::continuous_group(recipient.tag)
        || color.value_type != ValueType::Int
        || donor.value_type != ValueType::Target
        || inputs.as_slice() != [*color, *donor]
        || mask.count_ones() > 1
        || mask > 16
    {
        return Err(StaticProgramError);
    }
    Ok(Some(
        StaticOperation::GrantActivatedAbilitiesFromPermanent {
            target_capture: recipient.tag,
            donor_capture: lender.tag,
            spend_color: (mask != 0).then_some(mask),
        },
    ))
}

#[cfg(test)]
mod tests {
    use super::{ContributionKind, Operation, Program, ProgramKind, StaticOperation};
    use crate::decode_static_operation;
    use vizier_rules::{
        CONTINUATION_VERSION, CaptureKind, CaptureSpec, IR_VERSION, Register, ValueType,
    };

    fn borrowed(mask: i64) -> Program {
        let color = Register::new(0, ValueType::Int);
        let lender = Register::new(1, ValueType::Target);
        Program {
            version: IR_VERSION,
            continuation_version: CONTINUATION_VERSION,
            kind: ProgramKind::ContinuousContribution,
            parameters: vec![],
            captures: vec![
                CaptureSpec {
                    tag: 0,
                    kind: CaptureKind::SourceAtCreation,
                    value_type: ValueType::Object,
                },
                CaptureSpec {
                    tag: 1,
                    kind: CaptureKind::ChosenValue,
                    value_type: ValueType::Target,
                },
            ],
            required_capabilities: std::collections::BTreeSet::new(),
            operations: vec![
                Operation::ConstInt {
                    out: color,
                    value: mask,
                },
                Operation::LoadCapture {
                    out: lender,
                    capture_tag: 1,
                },
                Operation::EmitContribution {
                    kind: ContributionKind::GrantActivatedAbilitiesFromPermanent,
                    inputs: vec![color, lender],
                },
                Operation::Return,
            ],
        }
    }

    #[test]
    fn activated_snapshot_binds_distinct_captures_and_one_color() {
        let kind = ContributionKind::GrantActivatedAbilitiesFromPermanent;
        assert!(ContributionKind::ALL.contains(&kind));
        assert_eq!(ContributionKind::from_tag(65), Some(kind));
        assert_eq!(kind.tag(), 65);
        assert_eq!(ContributionKind::from_tag(255), None);
        for mask in [0_u8, 1, 2, 4, 8, 16] {
            let mut program = borrowed(i64::from(mask));
            let expected = StaticOperation::GrantActivatedAbilitiesFromPermanent {
                target_capture: 0,
                donor_capture: 1,
                spend_color: (mask != 0).then_some(mask),
            };
            assert_eq!(decode_static_operation(&program).unwrap(), expected);
            program.captures[0].kind = CaptureKind::LockedTarget;
            program.captures[0].value_type = ValueType::Target;
            assert_eq!(decode_static_operation(&program).unwrap(), expected);
        }
        for mask in [-1, 3, 31, 32, 256] {
            assert!(decode_static_operation(&borrowed(mask)).is_err());
        }
        let mut program = borrowed(2);
        program.captures[1].tag = 0;
        assert!(decode_static_operation(&program).is_err());
        let mut program = borrowed(2);
        program.captures[1].kind = CaptureKind::LockedTarget;
        assert!(decode_static_operation(&program).is_err());
        let mut program = borrowed(2);
        let Operation::EmitContribution { inputs, .. } = &mut program.operations[2] else {
            panic!("expected contribution")
        };
        inputs.reverse();
        assert!(decode_static_operation(&program).is_err());
    }
}

use crate::{NumberExpr, NumberVariable};
use vizier_rules::{
    CaptureKind, CaptureSpec, Operation, Program, ProgramKind, ProposalKind, QueryKind, Register,
    ValueType,
};

pub(super) fn number(program: &Program, register: Register) -> Option<NumberExpr> {
    let [source, target] = program.parameters.as_slice() else {
        return None;
    };
    let [
        Operation::Capture {
            capture_tag: 0,
            value: captured_source,
        },
        Operation::ValidateTarget {
            target: validated,
            target_spec: 1,
        },
        Operation::Query {
            out: power,
            kind: QueryKind::ObjectPower,
            inputs: power_inputs,
        },
        Operation::ConstInt {
            out: zero,
            value: 0,
        },
        Operation::CheckedSubtractFloorZero {
            out: amount,
            left,
            right,
        },
        Operation::ProposeEvent {
            kind: ProposalKind::Damage,
            inputs: damage_inputs,
        },
        Operation::Return,
    ] = program.operations.as_slice()
    else {
        return None;
    };
    if program.kind != ProgramKind::Resolution
        || program.captures
            != [CaptureSpec {
                tag: 0,
                kind: CaptureKind::SourceAtCreation,
                value_type: ValueType::Object,
            }]
        || captured_source != source
        || source.value_type != ValueType::Object
        || target.value_type != ValueType::Target
        || validated != target
        || power_inputs != &[*source]
        || left != power
        || right != zero
        || *amount != register
        || damage_inputs != &[*target, register]
    {
        return None;
    }
    Some(NumberExpr::Variable(NumberVariable::Star))
}

/// An explicit damage-source capture changes the rendered subject only when
/// its producer is the complete attached-source damage contract.
pub(in crate::rules_text) fn damage_source_is_attached(
    program: &Program,
) -> Result<bool, super::RulesTextErrorKind> {
    use vizier_rules::{CaptureKind, CaptureSpec, DAMAGE_SOURCE_CAPTURE};
    if !program
        .captures
        .iter()
        .any(|capture| capture.tag == DAMAGE_SOURCE_CAPTURE)
    {
        return Ok(false);
    }
    let invalid =
        || super::RulesTextErrorKind::InvalidProgramShape("attached damage source capture");
    let [source, target] = program.parameters.as_slice() else {
        return Err(invalid());
    };
    let [
        CaptureSpec {
            tag: 0,
            kind: CaptureKind::SourceAtCreation,
            value_type: ValueType::Object,
        },
        CaptureSpec {
            tag: DAMAGE_SOURCE_CAPTURE,
            kind: CaptureKind::SourceAtCreation,
            value_type: ValueType::Object,
        },
    ] = program.captures.as_slice()
    else {
        return Err(invalid());
    };
    let [
        Operation::Capture {
            capture_tag: 0,
            value: captured_source,
        },
        Operation::ValidateTarget {
            target: validated,
            target_spec: 1,
        },
        Operation::Query {
            out: attached,
            kind: QueryKind::AttachedObject,
            inputs,
        },
        Operation::Capture {
            capture_tag: DAMAGE_SOURCE_CAPTURE,
            value,
        },
        Operation::ConstInt { out: amount, .. },
        Operation::ProposeEvent {
            kind: ProposalKind::Damage,
            inputs: damage_inputs,
        },
        Operation::Return,
    ] = program.operations.as_slice()
    else {
        return Err(invalid());
    };
    if program.kind != ProgramKind::Resolution
        || source.value_type != ValueType::Object
        || target.value_type != ValueType::Target
        || captured_source != source
        || target != validated
        || inputs != &[*source]
        || value != attached
        || damage_inputs != &[*target, *amount]
    {
        return Err(invalid());
    }
    Ok(true)
}

#[cfg(test)]
pub(crate) mod tests {
    use super::{CaptureKind, CaptureSpec, number};
    use crate::{NumberExpr, NumberVariable};
    use std::collections::BTreeSet;
    use vizier_rules::{
        CONTINUATION_VERSION, IR_VERSION, Operation, Program, ProgramKind, ProposalKind, QueryKind,
        Register, ValueType,
    };

    fn program(power_source: Register) -> Program {
        let source = Register::new(0, ValueType::Object);
        let target = Register::new(1, ValueType::Target);
        let power = Register::new(2, ValueType::Int);
        let zero = Register::new(3, ValueType::Int);
        let amount = Register::new(4, ValueType::Int);
        Program {
            version: IR_VERSION,
            continuation_version: CONTINUATION_VERSION,
            kind: ProgramKind::Resolution,
            parameters: vec![source, target],
            captures: vec![CaptureSpec {
                tag: 0,
                kind: CaptureKind::SourceAtCreation,
                value_type: ValueType::Object,
            }],
            required_capabilities: BTreeSet::new(),
            operations: vec![
                Operation::Capture {
                    capture_tag: 0,
                    value: source,
                },
                Operation::ValidateTarget {
                    target,
                    target_spec: 1,
                },
                Operation::Query {
                    out: power,
                    kind: QueryKind::ObjectPower,
                    inputs: vec![power_source],
                },
                Operation::ConstInt {
                    out: zero,
                    value: 0,
                },
                Operation::CheckedSubtractFloorZero {
                    out: amount,
                    left: power,
                    right: zero,
                },
                Operation::ProposeEvent {
                    kind: ProposalKind::Damage,
                    inputs: vec![target, amount],
                },
                Operation::Return,
            ],
        }
    }

    pub(crate) fn decodes_damage_sources_power_as_star() {
        let source = Register::new(0, ValueType::Object);
        let program = program(source);
        assert_eq!(
            number(&program, Register::new(4, ValueType::Int)),
            Some(NumberExpr::Variable(NumberVariable::Star))
        );
    }

    pub(crate) fn does_not_decode_a_different_objects_power_as_source_power() {
        let other = Register::new(3, ValueType::Object);
        let program = program(other);
        assert_eq!(number(&program, Register::new(4, ValueType::Int)), None);
    }
}

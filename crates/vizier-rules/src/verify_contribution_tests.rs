use super::{
    BTreeSet, CONTINUATION_VERSION, NativeRegistry, ProgramKind, Register, ValueType,
    VerificationErrorKind, verify,
};
use crate::{ContributionKind, IR_VERSION, Operation, Program};

pub(super) fn continuous_contribution_kinds_verify_exact_operands_and_scope() {
    let color = Register::new(0, ValueType::Int);
    let exempt = Register::new(1, ValueType::Bool);
    let mut program = Program {
        version: IR_VERSION,
        continuation_version: CONTINUATION_VERSION,
        kind: ProgramKind::ContinuousContribution,
        parameters: Vec::new(),
        captures: Vec::new(),
        required_capabilities: BTreeSet::new(),
        operations: vec![
            Operation::ConstInt {
                out: color,
                value: 1,
            },
            Operation::ConstBool {
                out: exempt,
                value: true,
            },
            Operation::EmitContribution {
                kind: ContributionKind::ProtectionFromColor,
                inputs: vec![color, exempt],
            },
            Operation::Return,
        ],
    };

    assert!(verify(&program, &NativeRegistry::default()).is_ok());
    let tags = ContributionKind::ALL.map(ContributionKind::tag);
    assert_eq!(tags.into_iter().collect::<BTreeSet<_>>().len(), tags.len());
    assert!(
        ContributionKind::ALL
            .into_iter()
            .all(|kind| ContributionKind::from_tag(kind.tag()) == Some(kind))
    );
    let controller_inputs = ContributionKind::SetControllerToCapturedPlayer.inputs();
    assert_eq!(controller_inputs, &[ValueType::Target]);
    assert_eq!(ContributionKind::SetBasePower.inputs(), &[ValueType::Int]);
    assert_eq!(
        ContributionKind::ModifyAttachedPowerToughnessSnowLands.tag(),
        31
    );
    assert!(
        ContributionKind::ModifyAttachedPowerToughnessSnowLands
            .inputs()
            .is_empty()
    );
    assert_eq!(
        ContributionKind::SetNonbasicLandType.inputs(),
        &[ValueType::Int]
    );
    assert_eq!(
        ContributionKind::DefinePowerToughness.inputs(),
        &[
            ValueType::Bool,
            ValueType::Int,
            ValueType::Bool,
            ValueType::Int,
        ]
    );
    assert_eq!(
        ContributionKind::ChangeCardTypes.inputs(),
        &[ValueType::Int, ValueType::Int, ValueType::Int]
    );

    program.kind = ProgramKind::Resolution;
    assert_eq!(
        verify(&program, &NativeRegistry::default())
            .expect_err("contribution outside continuous program")
            .kind,
        VerificationErrorKind::ContributionProgramKindMismatch
    );
    program.kind = ProgramKind::ContinuousContribution;
    let Operation::EmitContribution { inputs, .. } = &mut program.operations[2] else {
        unreachable!()
    };
    inputs.pop();
    assert_eq!(
        verify(&program, &NativeRegistry::default())
            .expect_err("incomplete contribution operands")
            .kind,
        VerificationErrorKind::ArityMismatch
    );
}

#[test]
fn switch_contribution_requires_zero_operands_and_continuous_scope() {
    let register = Register::new(0, ValueType::Int);
    let mut program = Program {
        version: IR_VERSION,
        continuation_version: CONTINUATION_VERSION,
        kind: ProgramKind::ContinuousContribution,
        parameters: Vec::new(),
        captures: Vec::new(),
        required_capabilities: BTreeSet::new(),
        operations: vec![
            Operation::ConstInt {
                out: register,
                value: 1,
            },
            Operation::EmitContribution {
                kind: ContributionKind::SwitchPowerToughness,
                inputs: Vec::new(),
            },
            Operation::Return,
        ],
    };
    assert!(verify(&program, &NativeRegistry::default()).is_ok());
    let Operation::EmitContribution { inputs, .. } = &mut program.operations[1] else {
        unreachable!()
    };
    inputs.push(register);
    assert_eq!(
        verify(&program, &NativeRegistry::default())
            .unwrap_err()
            .kind,
        VerificationErrorKind::ArityMismatch
    );
    let Operation::EmitContribution { inputs, .. } = &mut program.operations[1] else {
        unreachable!()
    };
    inputs.clear();
    program.kind = ProgramKind::Resolution;
    assert_eq!(
        verify(&program, &NativeRegistry::default())
            .unwrap_err()
            .kind,
        VerificationErrorKind::ContributionProgramKindMismatch
    );
    assert_eq!(ContributionKind::from_tag(u8::MAX), None);
}

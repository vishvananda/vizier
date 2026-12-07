use std::collections::BTreeSet;

use vizier_rules::{
    CONTINUATION_VERSION, CaptureKind, CaptureSpec, ContributionKind, IR_VERSION, Operation,
    Program, ProgramKind, Register, ValueType,
};

use crate::{AbilityAst, BasicLandType, EffectSpec, ManaColor};

pub(super) fn lower_effect(effect: &EffectSpec) -> Option<Program> {
    match effect {
        EffectSpec::BasicLandManaReplacement { replacements, .. } => {
            Some(basic_land_mana_replacement_program(replacements))
        }
        _ => None,
    }
}

pub(crate) fn basic_land_mana_replacement(
    replacements: Vec<(BasicLandType, ManaColor)>,
) -> (AbilityAst, &'static str, &'static str) {
    (
        crate::ability_spec::static_effect_ast(EffectSpec::BasicLandManaReplacement {
            replacements,
            selector: super::land_selector(Vec::new(), false),
        }),
        "static.tapped_for_mana_replacement",
        "mana.tapped_for_mana_replacement",
    )
}

pub(super) fn basic_land_mana_replacement_program(
    replacements: &[(BasicLandType, ManaColor)],
) -> Program {
    let mut operations = Vec::with_capacity(replacements.len() * 3 + 1);
    for (index, (from, to)) in replacements.iter().enumerate() {
        let base = u16::try_from(index.checked_mul(2).expect("replacement register count"))
            .expect("replacement register index");
        let from_register = Register::new(base, ValueType::Int);
        let to_register = Register::new(base + 1, ValueType::Int);
        operations.extend([
            Operation::ConstInt {
                out: from_register,
                value: i64::from(from.runtime_bit()),
            },
            Operation::ConstInt {
                out: to_register,
                value: *to as i64,
            },
            Operation::EmitContribution {
                kind: ContributionKind::ReplaceBasicLandMana,
                inputs: vec![from_register, to_register],
            },
        ]);
    }
    operations.push(Operation::Return);
    Program {
        version: IR_VERSION,
        continuation_version: CONTINUATION_VERSION,
        kind: ProgramKind::ContinuousContribution,
        parameters: Vec::new(),
        captures: Vec::new(),
        required_capabilities: BTreeSet::new(),
        operations,
    }
}

pub(crate) fn captured_land_type_landwalk_program() -> Program {
    let land_type = Register::new(0, ValueType::Int);
    Program {
        version: IR_VERSION,
        continuation_version: CONTINUATION_VERSION,
        kind: ProgramKind::ContinuousContribution,
        parameters: Vec::new(),
        captures: vec![
            CaptureSpec {
                tag: 0,
                kind: CaptureKind::SourceAtCreation,
                value_type: ValueType::Object,
            },
            CaptureSpec {
                tag: 1,
                kind: CaptureKind::ChosenValue,
                value_type: ValueType::Int,
            },
        ],
        required_capabilities: BTreeSet::new(),
        operations: vec![
            Operation::LoadCapture {
                out: land_type,
                capture_tag: 1,
            },
            Operation::EmitContribution {
                kind: ContributionKind::GrantLandTypeLandwalk,
                inputs: vec![land_type],
            },
            Operation::Return,
        ],
    }
}

pub(crate) fn captured_snow_land_type_landwalk_program() -> Program {
    captured_snow_land_type_landwalk_program_with_captures(0, 1)
}

pub(crate) fn captured_snow_land_type_landwalk_program_with_captures(
    target_capture: u16,
    land_type_capture: u16,
) -> Program {
    let land_type = Register::new(0, ValueType::Int);
    Program {
        version: IR_VERSION,
        continuation_version: CONTINUATION_VERSION,
        kind: ProgramKind::ContinuousContribution,
        parameters: Vec::new(),
        captures: vec![
            CaptureSpec {
                tag: target_capture,
                kind: CaptureKind::LockedTarget,
                value_type: ValueType::Target,
            },
            CaptureSpec {
                tag: land_type_capture,
                kind: CaptureKind::ChosenValue,
                value_type: ValueType::Int,
            },
        ],
        required_capabilities: BTreeSet::new(),
        operations: vec![
            Operation::LoadCapture {
                out: land_type,
                capture_tag: land_type_capture,
            },
            Operation::EmitContribution {
                kind: ContributionKind::GrantSnowLandTypeLandwalk,
                inputs: vec![land_type],
            },
            Operation::Return,
        ],
    }
}

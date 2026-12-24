use std::collections::BTreeSet;

use vizier_rules::{
    ActionKind, CONTINUATION_VERSION, Capability, CaptureKind, CaptureSpec, ContributionKind,
    DurationKind, IR_VERSION, Operation, Program, ProgramKind, Register, ValueType,
};

use crate::{BasicLandType, EffectDuration, EffectSpec, ManaColor, NumberExpr};

use super::{POWER_CAPTURE, TARGET_CAPTURE, TOUGHNESS_CAPTURE, object_set_pump_resolution};

const MANA_ADD_MARKER_CAPTURE: u16 = 4;
const MANA_REPLACE_MARKER_CAPTURE: u16 = 5;

#[derive(Clone, Copy)]
pub(crate) struct ParityBranch<T> {
    pub(crate) pump: T,
    pub(crate) land_type: BasicLandType,
    pub(crate) output: ManaColor,
    pub(crate) amount: Option<u32>,
}

fn parity_branch_spec(effects: &[EffectSpec]) -> Option<ParityBranch<&EffectSpec>> {
    let [first, second] = effects else {
        return None;
    };
    let ((
        pump @ EffectSpec::Primitive(crate::EffectPrimitive::ModifyCharacteristicsOfSet { .. }),
        mana @ EffectSpec::ManaProduction { .. },
    )
    | (
        mana @ EffectSpec::ManaProduction { .. },
        pump @ EffectSpec::Primitive(crate::EffectPrimitive::ModifyCharacteristicsOfSet { .. }),
    )) = (first, second)
    else {
        return None;
    };
    let EffectSpec::Primitive(crate::EffectPrimitive::ModifyCharacteristicsOfSet {
        changes:
            crate::CharacteristicValues {
                values: [power, toughness],
                keys: std::marker::PhantomData,
            },
        selection: crate::MagicCharacteristicSetSelection { exclude_source, .. },
        ..
    }) = pump
    else {
        return None;
    };
    if *exclude_source
        || [power, toughness]
            .into_iter()
            .any(|value| matches!(value, NumberExpr::Variable(_)))
    {
        return None;
    }
    let EffectSpec::ManaProduction {
        land_type,
        controller: None,
        output,
        amount,
    } = mana
    else {
        return None;
    };
    Some(ParityBranch {
        pump,
        land_type: (*land_type)?,
        output: *output,
        amount: *amount,
    })
}

pub(crate) fn permanent_count_parity_contributions(
    odd: &[EffectSpec],
    even: &[EffectSpec],
) -> Option<Vec<Program>> {
    let odd = parity_branch_spec(odd)?;
    let even = parity_branch_spec(even)?;
    Some(contributions(&odd, &even))
}

pub(crate) fn contributions<T>(odd: &ParityBranch<T>, even: &ParityBranch<T>) -> Vec<Program> {
    vec![
        super::captured_power_toughness_contribution(),
        mana_production_contribution(
            contribution_kind(odd.amount),
            MANA_ADD_MARKER_CAPTURE,
            Some(odd.land_type),
            odd.output,
            odd.amount,
        ),
        mana_production_contribution(
            contribution_kind(even.amount),
            MANA_REPLACE_MARKER_CAPTURE,
            Some(even.land_type),
            even.output,
            even.amount,
        ),
    ]
}

const fn contribution_kind(amount: Option<u32>) -> ContributionKind {
    if amount.is_some() {
        ContributionKind::AddManaOnTap
    } else {
        ContributionKind::ReplaceManaProduction
    }
}

pub(crate) fn mana_production_contribution(
    kind: ContributionKind,
    marker_capture: u16,
    land_type: Option<BasicLandType>,
    output: ManaColor,
    amount: Option<u32>,
) -> Program {
    let land_type_register = Register::new(0, ValueType::Int);
    let output_register = Register::new(1, ValueType::Int);
    let amount_register = Register::new(2, ValueType::Int);
    let (inputs, mut operations) = (
        match amount {
            Some(_) => vec![land_type_register, output_register, amount_register],
            None => vec![land_type_register, output_register],
        },
        vec![
            Operation::ConstInt {
                out: land_type_register,
                value: land_type.map_or(0, |value| i64::from(value.runtime_bit())),
            },
            Operation::ConstInt {
                out: output_register,
                value: output as i64,
            },
        ],
    );
    if let Some(amount) = amount {
        operations.push(Operation::ConstInt {
            out: amount_register,
            value: i64::from(amount),
        });
    }
    operations.extend([
        Operation::EmitContribution { kind, inputs },
        Operation::Return,
    ]);
    Program {
        version: IR_VERSION,
        continuation_version: CONTINUATION_VERSION,
        kind: ProgramKind::ContinuousContribution,
        parameters: Vec::new(),
        captures: vec![CaptureSpec {
            tag: marker_capture,
            kind: CaptureKind::ChosenValue,
            value_type: ValueType::Int,
        }],
        required_capabilities: BTreeSet::new(),
        operations,
    }
}

pub(crate) fn permanent_count_parity_resolution(
    odd: &[EffectSpec],
    even: &[EffectSpec],
) -> Option<Program> {
    let build = |effects| {
        Some(object_set_pump_resolution(
            parity_branch_spec(effects)?.pump,
            EffectDuration::UntilEndOfTurn,
            ProgramKind::TriggerResolution,
        ))
    };
    Some(resolution(build(odd)?, build(even)?))
}

/// Both branches capture their selected creatures at resolution. Only the
/// executed branch installs a mana change, using its own marker.
pub(crate) fn resolution(odd: Program, even: Program) -> Program {
    let ability = Register::new(0, ValueType::Ability);
    let marker = Register::new(40, ValueType::Int);
    let duration = Register::new(41, ValueType::Duration);
    let odd = parity_branch(odd, MANA_ADD_MARKER_CAPTURE, 1, ability, marker, duration);
    let even_branch = parity_branch(
        even,
        MANA_REPLACE_MARKER_CAPTURE,
        1,
        ability,
        marker,
        duration,
    );
    let (mut operations, even) = crate::compiler_trigger_condition::permanent_count_parity_test(
        Register::new(29, ValueType::Unit),
        true,
    );
    operations.extend([
        Operation::If {
            condition: even,
            then_operations: even_branch,
            else_operations: odd,
        },
        Operation::Return,
    ]);
    Program {
        version: IR_VERSION,
        continuation_version: CONTINUATION_VERSION,
        kind: ProgramKind::TriggerResolution,
        parameters: vec![ability],
        captures: vec![
            CaptureSpec {
                tag: TARGET_CAPTURE,
                kind: CaptureKind::LockedTarget,
                value_type: ValueType::Target,
            },
            CaptureSpec {
                tag: POWER_CAPTURE,
                kind: CaptureKind::ChosenValue,
                value_type: ValueType::Int,
            },
            CaptureSpec {
                tag: TOUGHNESS_CAPTURE,
                kind: CaptureKind::ChosenValue,
                value_type: ValueType::Int,
            },
            CaptureSpec {
                tag: MANA_ADD_MARKER_CAPTURE,
                kind: CaptureKind::ChosenValue,
                value_type: ValueType::Int,
            },
            CaptureSpec {
                tag: MANA_REPLACE_MARKER_CAPTURE,
                kind: CaptureKind::ChosenValue,
                value_type: ValueType::Int,
            },
        ],
        required_capabilities: BTreeSet::from([
            Capability::RegionQuery,
            Capability::CandidateSelection,
            Capability::CoreAction(ActionKind::CreateContinuousEffect),
        ]),
        operations,
    }
}

fn parity_branch(
    pump: Program,
    marker_capture: u16,
    marker_value: i64,
    ability: Register,
    marker: Register,
    duration: Register,
) -> Vec<Operation> {
    let mut operations = pump.operations;
    assert!(matches!(operations.pop(), Some(Operation::Return)));
    operations.extend([
        Operation::ConstInt {
            out: marker,
            value: marker_value,
        },
        Operation::Capture {
            capture_tag: marker_capture,
            value: marker,
        },
        Operation::ConstDuration {
            out: duration,
            value: DurationKind::UntilEndOfTurn,
        },
        Operation::ApplyAction {
            kind: ActionKind::CreateContinuousEffect,
            inputs: vec![ability, duration],
            continuation_slot: None,
            item_bound: 1,
        },
    ]);
    operations
}

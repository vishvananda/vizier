use std::collections::BTreeSet;

use vizier_rules::{
    CONTINUATION_VERSION, ContributionKind, IR_VERSION, Operation, Program, ProgramKind, Register,
    ValueType,
};

pub(crate) fn static_power_toughness_program(
    power: i64,
    toughness: i64,
    keyword: Option<crate::GrantedKeyword>,
) -> Program {
    let power_register = Register::new(0, ValueType::Int);
    let toughness_register = Register::new(1, ValueType::Int);
    let mut program = Program {
        version: IR_VERSION,
        continuation_version: CONTINUATION_VERSION,
        kind: ProgramKind::ContinuousContribution,
        parameters: Vec::new(),
        captures: Vec::new(),
        required_capabilities: BTreeSet::new(),
        operations: vec![
            Operation::ConstInt {
                out: power_register,
                value: power,
            },
            Operation::ConstInt {
                out: toughness_register,
                value: toughness,
            },
            Operation::EmitContribution {
                kind: ContributionKind::ModifyPowerToughness,
                inputs: vec![power_register, toughness_register],
            },
            Operation::Return,
        ],
    };
    let Some(keyword) = keyword else {
        return program;
    };
    let Some(Operation::Return) = program.operations.pop() else {
        unreachable!("power/toughness program ends with return");
    };
    let keyword_register = Register::new(2, ValueType::Int);
    program.operations.extend([
        Operation::ConstInt {
            out: keyword_register,
            value: keyword.runtime_tag(),
        },
        Operation::EmitContribution {
            kind: ContributionKind::GrantKeyword,
            inputs: vec![keyword_register],
        },
        Operation::Return,
    ]);
    program
}

pub(crate) fn static_power_toughness_by_counter_program(
    power: i64,
    toughness: i64,
    counter: crate::CounterKind,
    count_source: crate::ability_spec::CounterCountSource,
) -> Program {
    let kind = match count_source {
        crate::ability_spec::CounterCountSource::Source => {
            ContributionKind::ModifyPowerToughnessBySourceCounters
        }
        crate::ability_spec::CounterCountSource::Opponents => {
            ContributionKind::ModifyPowerToughnessByOpponentCounters
        }
    };
    counter_scaled_program(power, toughness, counter, kind)
}

/// The same modifier scaled by each affected object's own counters.
pub(crate) fn static_power_toughness_by_own_counter_program(
    power: i64,
    toughness: i64,
    counter: crate::CounterKind,
) -> Program {
    let kind = ContributionKind::ModifyPowerToughnessByOwnCounters;
    counter_scaled_program(power, toughness, counter, kind)
}

fn counter_scaled_program(
    power: i64,
    toughness: i64,
    counter: crate::CounterKind,
    kind: ContributionKind,
) -> Program {
    let counter_register = Register::new(0, ValueType::Int);
    let power_register = Register::new(1, ValueType::Int);
    let toughness_register = Register::new(2, ValueType::Int);
    Program {
        version: IR_VERSION,
        continuation_version: CONTINUATION_VERSION,
        kind: ProgramKind::ContinuousContribution,
        parameters: Vec::new(),
        captures: Vec::new(),
        required_capabilities: BTreeSet::new(),
        operations: vec![
            Operation::ConstInt {
                out: counter_register,
                value: counter.runtime_tag(),
            },
            Operation::ConstInt {
                out: power_register,
                value: power,
            },
            Operation::ConstInt {
                out: toughness_register,
                value: toughness,
            },
            Operation::EmitContribution {
                kind,
                inputs: vec![counter_register, power_register, toughness_register],
            },
            Operation::Return,
        ],
    }
}

pub(crate) fn lower_conditional_static_effects(spec: &crate::AbilitySpec) -> Option<Program> {
    let programs = conditional_static_effect_programs(spec)?;
    (programs.len() > 1).then(|| programs[0].clone())
}

pub(crate) fn supplemental_conditional_static_effects(
    spec: &crate::AbilitySpec,
) -> Option<Vec<Program>> {
    let programs = conditional_static_effect_programs(spec)?;
    (programs.len() > 1).then(|| programs.into_iter().skip(1).collect())
}

fn conditional_static_effect_programs(spec: &crate::AbilitySpec) -> Option<Vec<Program>> {
    spec.effects
        .iter()
        .map(
            |effect| match super::lower_conditional_static_effect(effect) {
                std::ops::ControlFlow::Break(program) => program,
                std::ops::ControlFlow::Continue(()) => None,
            },
        )
        .collect()
}

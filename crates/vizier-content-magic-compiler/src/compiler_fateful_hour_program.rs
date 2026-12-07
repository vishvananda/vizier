//! Lower life guards using the existing player query and integer comparison.
use crate::{AbilitySpec, EffectCondition, EffectSpec};
use vizier_rules::{
    Capability, IntegerComparison, Operation, Program, QueryKind, Register, ValueType,
};

pub(crate) fn lower(spec: &AbilitySpec) -> Option<Program> {
    let mut threshold = None;
    let mut normal = spec.clone();
    let mut enhanced = spec.clone();
    normal.effects.clear();
    enhanced.effects.clear();
    for effect in &spec.effects {
        if let EffectSpec::Conditional {
            condition: EffectCondition::SourceControllerLifeAtMost(value),
            effect,
            otherwise,
        } = effect
        {
            if threshold.is_some_and(|old| old != *value) {
                return None;
            }
            threshold = Some(*value);
            enhanced.effects.push(*effect.clone());
            if let Some(otherwise) = otherwise {
                normal.effects.push(*otherwise.clone());
            }
        } else {
            normal.effects.push(effect.clone());
            enhanced.effects.push(effect.clone());
        }
    }
    let threshold = threshold?;
    let mut program = crate::compiler_program_sequence::sequence(&enhanced)?;
    let mut fallback = if normal.effects.is_empty() {
        Vec::new()
    } else {
        let other = crate::compiler_program_sequence::sequence(&normal)?;
        crate::compiler_program_sequence::bind(&mut program, other)?
    };
    if fallback.last() == Some(&Operation::Return) {
        fallback.pop();
    }
    if program.operations.pop()? != Operation::Return {
        return None;
    }
    let next = crate::compiler_schedule::plan::maximum_register_index(&Program {
        operations: [program.operations.clone(), fallback.clone()].concat(),
        ..program.clone()
    })
    .checked_add(1)?;
    let controller = program
        .parameters
        .iter()
        .find(|r| r.value_type == ValueType::Player)
        .copied()?;
    let life = Register::new(next, ValueType::Int);
    let limit = Register::new(next.checked_add(1)?, ValueType::Int);
    let holds = Register::new(next.checked_add(2)?, ValueType::Bool);
    let enhanced = std::mem::take(&mut program.operations);
    program.required_capabilities.insert(Capability::StateQuery);
    program.operations = vec![
        Operation::Query {
            out: life,
            kind: QueryKind::PlayerLifeTotal,
            inputs: vec![controller],
        },
        Operation::ConstInt {
            out: limit,
            value: threshold,
        },
        Operation::CompareInt {
            out: holds,
            left: life,
            right: limit,
            comparison: IntegerComparison::LessThanOrEqual,
        },
        Operation::If {
            condition: holds,
            then_operations: enhanced,
            else_operations: fallback,
        },
        Operation::Return,
    ];
    Some(program)
}

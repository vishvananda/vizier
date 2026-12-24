//! Guard ordinary programs with a source-relative characteristic count.
use crate::{AbilityKind, AbilitySpec, EffectCondition, EffectSpec};
use vizier_rules::{
    Capability, IntegerComparison, Operation, Program, QueryKind, Register, ValueType,
};

pub(super) fn lower_static(effect: &EffectSpec) -> Option<Program> {
    let EffectSpec::Conditional {
        condition: EffectCondition::SourceCountAtLeast { count, minimum },
        effect,
        otherwise: None,
    } = effect
    else {
        return None;
    };
    let program = crate::compiler_static::lower_effect(effect)?;
    guard(program, *count, *minimum, Vec::new())
}

pub(super) fn lower(spec: &AbilitySpec) -> Option<Program> {
    if spec.kind == AbilityKind::Static {
        return None;
    }
    let (last, base) = spec.effects.split_last()?;
    let EffectSpec::Conditional {
        condition: EffectCondition::SourceCountAtLeast { count, minimum },
        effect,
        otherwise,
    } = last
    else {
        return None;
    };
    let mut ordinary = spec.clone();
    ordinary.effects = vec![*effect.clone()];
    let mut enhanced = crate::compiler::lower_one_effect_spec(&ordinary)?;
    let mut fallback = Vec::new();
    if let Some(otherwise) = otherwise {
        if !base.is_empty() {
            return None;
        }
        ordinary.effects = vec![*otherwise.clone()];
        let normal = crate::compiler::lower_one_effect_spec(&ordinary)?;
        if normal.parameters != enhanced.parameters {
            return None;
        }
        enhanced
            .required_capabilities
            .extend(normal.required_capabilities);
        fallback = normal.operations;
        if fallback.pop()? != Operation::Return {
            return None;
        }
    }
    if base.is_empty() {
        return guard(enhanced, *count, *minimum, fallback);
    }
    if otherwise.is_some() {
        return None;
    }
    ordinary.effects = base.to_vec();
    let mut primary = crate::compiler::lower_spec(&ordinary);
    let prefix = primary.operations.clone();
    primary.operations = merge(&mut primary, enhanced, spec)?;
    let mut program = guard(primary, *count, *minimum, Vec::new())?;
    let mut prefix = prefix;
    if prefix.pop()? != Operation::Return {
        return None;
    }
    prefix.extend(program.operations);
    program.operations = prefix;
    Some(program)
}

fn merge(primary: &mut Program, branch: Program, spec: &AbilitySpec) -> Option<Vec<Operation>> {
    let mut next = crate::compiler::spell_cantrip::next_register_index(primary)?;
    let mut targets = spec
        .targets
        .iter()
        .map(|target| usize::from(target.maximum))
        .sum::<usize>();
    let controller = primary
        .parameters
        .iter()
        .find(|parameter| {
            if matches!(parameter.value_type, ValueType::Player | ValueType::Target) {
                if targets == 0 {
                    return parameter.value_type == ValueType::Player;
                }
                targets -= 1;
            }
            false
        })
        .copied();
    let mut bindings = std::collections::BTreeMap::new();
    for parameter in &branch.parameters {
        let shared = match parameter.value_type {
            ValueType::Player => controller,
            ValueType::Object => primary
                .parameters
                .iter()
                .find(|p| p.value_type == ValueType::Object)
                .copied(),
            _ => None,
        };
        let register = if let Some(shared) = shared {
            shared
        } else {
            let register = Register::new(next, parameter.value_type);
            next = next.checked_add(1)?;
            primary.parameters.push(register);
            register
        };
        bindings.insert(parameter.index, register);
    }
    // Allocate local registers after every bound parameter.
    let mut operations = branch.operations;
    let maximum = crate::compiler_schedule::plan::maximum_register_index(&Program {
        operations: operations.clone(),
        ..primary.clone()
    });
    maximum.checked_add(next)?;
    let slot_offset = next_slot(&primary.operations)?;
    next_slot(&operations)?.checked_add(slot_offset)?;
    crate::compiler_program_remap::operations(
        &mut operations,
        &|register| {
            bindings
                .get(&register.index)
                .copied()
                .unwrap_or_else(|| Register::new(register.index + next, register.value_type))
        },
        slot_offset,
    );
    primary
        .required_capabilities
        .extend(branch.required_capabilities);
    Some(operations)
}

pub(crate) fn guard(
    mut program: Program,
    count: crate::CharacteristicCount,
    minimum: u32,
    fallback: Vec<Operation>,
) -> Option<Program> {
    let mut namespace = program.clone();
    namespace.operations.extend(fallback.iter().cloned());
    let mut next = crate::compiler::spell_cantrip::next_register_index(&namespace)?;
    let source = if let Some(source) = program
        .parameters
        .iter()
        .find(|p| p.value_type == ValueType::Object)
        .copied()
    {
        source
    } else {
        let source = Register::new(next, ValueType::Object);
        next = next.checked_add(1)?;
        program.parameters.push(source);
        source
    };
    let selector = Register::new(next, ValueType::Int);
    let amount = Register::new(next.checked_add(1)?, ValueType::Int);
    let threshold = Register::new(next.checked_add(2)?, ValueType::Int);
    let holds = Register::new(next.checked_add(3)?, ValueType::Bool);
    let mut effects = std::mem::take(&mut program.operations);
    if effects.pop()? != Operation::Return {
        return None;
    }
    program.required_capabilities.insert(Capability::StateQuery);
    program.operations = vec![
        Operation::ConstInt {
            out: selector,
            value: count.runtime_tag(),
        },
        Operation::Query {
            out: amount,
            kind: QueryKind::ObjectCharacteristicCount,
            inputs: vec![source, selector],
        },
        Operation::ConstInt {
            out: threshold,
            value: i64::from(minimum),
        },
        Operation::CompareInt {
            out: holds,
            left: amount,
            right: threshold,
            comparison: IntegerComparison::GreaterThanOrEqual,
        },
        Operation::If {
            condition: holds,
            then_operations: effects,
            else_operations: fallback,
        },
        Operation::Return,
    ];
    Some(program)
}

fn next_slot(operations: &[Operation]) -> Option<u16> {
    crate::compiler_program_sequence::continuation_slots(operations)
        .last()
        .map_or(Some(0), |slot| slot.checked_add(1))
}

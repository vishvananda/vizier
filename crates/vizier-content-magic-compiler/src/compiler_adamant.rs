//! Adamant is an ability word: the actual colored casting payment decides the condition.
use crate::{AbilitySpec, EffectCondition, EffectSpec, ManaColor};
use vizier_rules::{Capability, IntegerComparison, Operation, QueryKind, Register, ValueType};

pub(super) fn lower(spec: &AbilitySpec) -> Option<vizier_rules::Program> {
    if let Some(program) = crate::compiler_adamant_composed::lower(spec) {
        return Some(program);
    }
    let [
        EffectSpec::Conditional {
            condition: EffectCondition::SpellManaSpentAtLeast { color, minimum },
            effect,
            otherwise: None,
        },
    ] = spec.effects.as_slice()
    else {
        return None;
    };
    let mut ordinary = spec.clone();
    ordinary.effects = vec![effect.as_ref().clone()];
    let mut program = crate::compiler::lower_spec(&ordinary);
    let base = crate::compiler_amass_composed::next_register(&program)?;
    base.checked_add(3)?;
    program.operations.pop();
    let inner = std::mem::take(&mut program.operations);
    let color_reg = Register::new(base, ValueType::Int);
    let count = Register::new(base + 1, ValueType::Int);
    let threshold = Register::new(base + 2, ValueType::Int);
    let holds = Register::new(base + 3, ValueType::Bool);
    program.required_capabilities.insert(Capability::StateQuery);
    program.operations = vec![
        Operation::ConstInt {
            out: color_reg,
            value: i64::from(color.map_or(0, ManaColor::runtime_bit)),
        },
        Operation::Query {
            out: count,
            kind: QueryKind::SpellManaSpent,
            inputs: vec![color_reg],
        },
        Operation::ConstInt {
            out: threshold,
            value: i64::from(*minimum),
        },
        Operation::CompareInt {
            out: holds,
            left: count,
            right: threshold,
            comparison: IntegerComparison::GreaterThanOrEqual,
        },
        Operation::If {
            condition: holds,
            then_operations: inner,
            else_operations: Vec::new(),
        },
        Operation::Return,
    ];
    Some(program)
}

#[cfg(test)]
#[path = "compiler_adamant_tests.rs"]
pub(crate) mod tests;

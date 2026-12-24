//! Morbid is an ability word. The condition uses the canonical turn death history.
use crate::{AbilityKind, EffectCondition, EffectSpec};
use vizier_rules::{Capability, IntegerComparison, Operation, QueryKind, Register, ValueType};

/// Guard the existing entry-counter replacement, rather than a later trigger.
pub(super) fn lower_entry(effect: &EffectSpec, kind: AbilityKind) -> Option<vizier_rules::Program> {
    let EffectSpec::Conditional {
        condition: EffectCondition::CreaturesDiedThisTurn,
        effect,
        otherwise: None,
    } = effect
    else {
        return None;
    };
    if !matches!(
        effect.as_ref(),
        EffectSpec::EntersWithCounters {
            count: crate::EntryCounterAmount::Expression(_),
            ..
        }
    ) {
        return None;
    }
    let program = crate::compiler_source_counters::lower_effect(effect, kind)?;
    Some(guard_entry(program))
}

/// Apply the turn's creature-death guard to an entry-counter program.
pub(super) fn guard_entry(mut program: vizier_rules::Program) -> vizier_rules::Program {
    let count = Register::new(3, ValueType::Int);
    let zero = Register::new(4, ValueType::Int);
    let holds = Register::new(5, ValueType::Bool);
    program.operations.pop();
    let entry = std::mem::take(&mut program.operations);
    program.required_capabilities.insert(Capability::StateQuery);
    program.operations = vec![
        Operation::Query {
            out: count,
            kind: QueryKind::CreaturesDiedThisTurn,
            inputs: Vec::new(),
        },
        Operation::ConstInt {
            out: zero,
            value: 0,
        },
        Operation::CompareInt {
            out: holds,
            left: count,
            right: zero,
            comparison: IntegerComparison::GreaterThan,
        },
        Operation::If {
            condition: holds,
            then_operations: entry,
            else_operations: Vec::new(),
        },
        Operation::Return,
    ];
    program
}

#[cfg(test)]
#[path = "compiler_morbid_tests.rs"]
pub(crate) mod tests;

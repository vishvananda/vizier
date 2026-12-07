//! The Celebration ability word labels a reusable, event-history condition.
use crate::EffectCondition;
use vizier_rules::{Capability, Operation, Program, ProgramKind, QueryKind, Register, ValueType};

pub(super) fn lower_condition(
    condition: &EffectCondition,
    negated: bool,
) -> Option<crate::PermanentSetCondition> {
    matches!(condition, EffectCondition::SourceControllerCelebration).then_some(
        crate::PermanentSetCondition {
            predicate: crate::PermanentSetPredicate::default(),
            quantifier: crate::PermanentSetQuantifier::SourceControllerCelebration,
            negated,
        },
    )
}

pub(super) fn condition_program() -> Program {
    let controller = Register::new(0, ValueType::Player);
    let holds = Register::new(1, ValueType::Bool);
    Program {
        version: vizier_rules::IR_VERSION,
        continuation_version: vizier_rules::CONTINUATION_VERSION,
        kind: ProgramKind::TriggerCondition,
        parameters: vec![controller],
        captures: Vec::new(),
        required_capabilities: [Capability::StateQuery].into(),
        operations: vec![
            Operation::Query {
                out: holds,
                kind: QueryKind::PlayerCelebration,
                inputs: vec![controller],
            },
            Operation::If {
                condition: holds,
                then_operations: Vec::new(),
                else_operations: vec![Operation::Fail { code: 1 }],
            },
            Operation::Return,
        ],
    }
}

#[cfg(test)]
#[path = "compiler_celebration_tests.rs"]
pub(crate) mod tests;

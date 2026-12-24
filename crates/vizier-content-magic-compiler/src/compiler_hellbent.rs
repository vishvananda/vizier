//! Hellbent is an ability word, not a keyword ability (CR 207.2c).
//! Its printed guard observes the current ability controller's empty hand.
use crate::EffectCondition;
use vizier_rules::{IntegerComparison, Operation, QueryKind, Register};

pub(super) fn activation_condition() -> crate::ActivationCondition {
    crate::ActivationCondition {
        value: crate::ActivationConditionValue::ActivatorHandSize,
        comparison: IntegerComparison::Equal,
        operand: 0,
    }
}

/// The ability word is presentation metadata, independent of the hand-size rule.
/// Keep the underlying mechanic so all ordinary effect renderers remain reusable.
pub(super) fn activation_mechanic(
    source: &str,
    spec: &crate::AbilitySpec,
    mechanic: &str,
) -> String {
    if source.starts_with("Hellbent — ")
        && spec
            .activation
            .as_ref()
            .is_some_and(|activation| activation.conditions.contains(&activation_condition()))
    {
        format!("hellbent.activation.{mechanic}")
    } else {
        mechanic.to_owned()
    }
}

pub(super) fn lower_condition(
    condition: &EffectCondition,
    negated: bool,
) -> Option<crate::PermanentSetCondition> {
    let quantifier = match condition {
        EffectCondition::SourceControllerHandEmpty => {
            crate::PermanentSetQuantifier::SourceControllerHandEmpty
        }
        EffectCondition::SourceControllerHandSizeAtLeast(minimum) if *minimum > 0 => {
            crate::PermanentSetQuantifier::SourceControllerHandSizeAtLeast(*minimum)
        }
        _ => return None,
    };
    Some(crate::PermanentSetCondition {
        quantifier,
        predicate: crate::PermanentSetPredicate::default(),
        negated,
    })
}

pub(super) fn guard_operations(
    controller: Register,
    count: Register,
    zero: Register,
    holds: Register,
) -> Vec<Operation> {
    vec![
        Operation::Query {
            out: count,
            kind: QueryKind::PlayerHandSize,
            inputs: vec![controller],
        },
        Operation::ConstInt {
            out: zero,
            value: 0,
        },
        Operation::CompareInt {
            out: holds,
            left: count,
            right: zero,
            comparison: IntegerComparison::Equal,
        },
    ]
}

pub(super) fn condition_program() -> vizier_rules::Program {
    let controller = Register::new(0, vizier_rules::ValueType::Player);
    let count = Register::new(1, vizier_rules::ValueType::Int);
    let zero = Register::new(2, vizier_rules::ValueType::Int);
    let holds = Register::new(3, vizier_rules::ValueType::Bool);
    let mut operations = guard_operations(controller, count, zero, holds);
    operations.extend([
        Operation::If {
            condition: holds,
            then_operations: Vec::new(),
            else_operations: vec![Operation::Fail { code: 1 }],
        },
        Operation::Return,
    ]);
    vizier_rules::Program {
        version: vizier_rules::IR_VERSION,
        continuation_version: vizier_rules::CONTINUATION_VERSION,
        kind: vizier_rules::ProgramKind::TriggerCondition,
        parameters: vec![controller],
        captures: Vec::new(),
        required_capabilities: [vizier_rules::Capability::StateQuery].into(),
        operations,
    }
}

#[cfg(test)]
pub(crate) mod tests;

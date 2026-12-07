//! Void is an ability word; one turn-history query guards ordinary typed effects.
use crate::{AbilityAst, AbilitySpec, EffectCondition, EffectSpec, TriggerConditionSpec};
use vizier_rules::{Capability, Operation, Program, QueryKind, Register, ValueType};

pub(super) fn bind_trigger(
    mut ast: AbilityAst,
    word: bool,
) -> Option<(AbilityAst, &'static str, &'static str)> {
    let AbilityAst::TriggeredEffects { trigger, .. } = &mut ast else {
        return None;
    };
    if trigger.intervening_condition.is_some() {
        return None;
    }
    trigger.intervening_condition = Some(TriggerConditionSpec::All(vec![
        EffectCondition::VoidCondition,
    ]));
    Some((
        ast,
        "trigger.void",
        if word {
            "void.trigger"
        } else {
            "turn_history.void_trigger"
        },
    ))
}

pub(super) fn condition_program() -> Program {
    let source = Register::new(0, ValueType::Object);
    let controller = Register::new(1, ValueType::Player);
    let holds = Register::new(2, ValueType::Bool);
    Program {
        version: vizier_rules::IR_VERSION,
        continuation_version: vizier_rules::CONTINUATION_VERSION,
        kind: vizier_rules::ProgramKind::TriggerCondition,
        parameters: vec![source, controller],
        captures: Vec::new(),
        required_capabilities: std::collections::BTreeSet::from([Capability::StateQuery]),
        operations: vec![
            Operation::Query {
                out: holds,
                kind: QueryKind::VoidCondition,
                inputs: Vec::new(),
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

pub(super) fn lower(spec: &AbilitySpec) -> Option<Program> {
    let [
        EffectSpec::Conditional {
            condition: EffectCondition::VoidCondition,
            effect,
            otherwise,
        },
    ] = spec.effects.as_slice()
    else {
        return None;
    };
    let mut ordinary = spec.clone();
    ordinary.effects = vec![effect.as_ref().clone()];
    let mut program = crate::compiler::lower_spec(&ordinary);
    if program.operations == [Operation::Return] {
        return None;
    }
    let fallback = if let Some(otherwise) = otherwise {
        ordinary.effects = vec![otherwise.as_ref().clone()];
        let mut other = crate::compiler::lower_spec(&ordinary);
        if other.parameters != program.parameters || other.captures != program.captures {
            return None;
        }
        program
            .required_capabilities
            .extend(other.required_capabilities);
        other.operations.pop();
        other.operations
    } else {
        Vec::new()
    };
    let holds = Register::new(
        crate::compiler_amass_composed::next_register(&program)?,
        ValueType::Bool,
    );
    program.operations.pop();
    let inner = std::mem::take(&mut program.operations);
    program.required_capabilities.insert(Capability::StateQuery);
    program.operations = vec![
        Operation::Query {
            out: holds,
            kind: QueryKind::VoidCondition,
            inputs: Vec::new(),
        },
        Operation::If {
            condition: holds,
            then_operations: inner,
            else_operations: fallback,
        },
        Operation::Return,
    ];
    Some(program)
}

#[cfg(test)]
#[path = "compiler_void_tests.rs"]
pub(crate) mod tests;

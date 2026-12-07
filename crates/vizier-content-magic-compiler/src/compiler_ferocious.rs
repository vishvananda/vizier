//! Ferocious has no intrinsic keyword: the printed condition guards ordinary typed effects.
use crate::{AbilityAst, AbilityKind, AbilitySpec, EffectCondition, EffectSpec};
use vizier_rules::{
    Capability, IntegerComparison, Operation, Program, QueryKind, Register, ValueType,
};

pub(crate) fn observed_attack(
    bound: i64,
    effects: Vec<EffectSpec>,
) -> (AbilityAst, &'static str, &'static str) {
    let mut trigger = crate::ability_spec::step_trigger_spec(
        crate::TriggerStep::Upkeep,
        crate::TriggerControllerScope::Any,
        crate::SourceTapCondition::Any,
    );
    trigger.event = crate::TriggerEventKind::AttackersDeclared;
    trigger.step = None;
    trigger.subject = crate::TriggerSubject::Source;
    trigger.observation_condition =
        Some(crate::TriggerObservationCondition::ControllerControlsCreaturePowerAtLeast(bound));
    let ast = crate::ability_spec::trigger_ast(trigger, effects);
    (ast, "trigger.ferocious_attack", "ferocious.attack")
}

pub(super) fn lower(spec: &AbilitySpec) -> Option<Program> {
    let [
        EffectSpec::Conditional {
            condition: EffectCondition::ControllerControlsCreaturePowerAtLeast(threshold),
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
    let player = if spec.kind == AbilityKind::Static {
        // Entry replacements observe the prospective controller of the incoming permanent.
        let incoming = *program.parameters.first()?;
        let player = Register::new(3, ValueType::Player);
        program.operations.insert(
            0,
            Operation::Query {
                out: player,
                kind: QueryKind::TargetController,
                inputs: vec![incoming],
            },
        );
        player
    } else {
        *program
            .parameters
            .iter()
            .find(|p| p.value_type == ValueType::Player)?
    };
    let fallback = if let Some(otherwise) = otherwise {
        ordinary.effects = vec![otherwise.as_ref().clone()];
        let other = crate::compiler::lower_spec(&ordinary);
        if other.parameters != program.parameters {
            return None;
        }
        program
            .required_capabilities
            .extend(other.required_capabilities);
        other
            .operations
            .into_iter()
            .filter(|op| *op != Operation::Return)
            .collect()
    } else {
        Vec::new()
    };
    let start = crate::compiler::spell_cantrip::next_register_index(&program)?;
    let threshold_reg = Register::new(start, ValueType::Int);
    let count = Register::new(start.checked_add(1)?, ValueType::Int);
    let zero = Register::new(start.checked_add(2)?, ValueType::Int);
    let holds = Register::new(start.checked_add(3)?, ValueType::Bool);
    let mut effects = std::mem::take(&mut program.operations);
    effects.pop();
    let mut prefix = Vec::new();
    if spec.kind == AbilityKind::Static {
        prefix.push(effects.remove(0));
    }
    prefix.extend([
        Operation::ConstInt {
            out: threshold_reg,
            value: *threshold,
        },
        Operation::Query {
            out: count,
            kind: QueryKind::ControlledCreaturesPowerAtLeastCount,
            inputs: vec![player, threshold_reg],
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
            then_operations: effects,
            else_operations: fallback,
        },
        Operation::Return,
    ]);
    program.operations = prefix;
    program.required_capabilities.insert(Capability::StateQuery);
    Some(program)
}

#[cfg(test)]
#[path = "compiler_ferocious_tests.rs"]
pub(crate) mod tests;

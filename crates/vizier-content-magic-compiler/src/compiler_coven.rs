//! Coven is an ability word; its guard counts distinct current creature powers.
use crate::{AbilityKind, AbilitySpec, EffectCondition, EffectSpec};
use vizier_rules::{
    Capability, IntegerComparison, Operation, Program, QueryKind, Register, ValueType,
};

pub(super) fn lower(spec: &AbilitySpec) -> Option<Program> {
    if spec.kind != AbilityKind::Spell {
        return None;
    }
    let EffectSpec::Conditional {
        condition: EffectCondition::ControllerDistinctCreaturePowersAtLeast(minimum),
        effect,
        otherwise: None,
    } = spec.effects.last()?
    else {
        return None;
    };
    let mut ordinary = spec.clone();
    *ordinary.effects.last_mut()? = effect.as_ref().clone();
    let mut program = crate::compiler::spell_cantrip::lower_program(&ordinary)?;
    let next = crate::compiler::spell_cantrip::next_register_index(&program)?;
    let tail = program.operations.len().checked_sub(3)?;
    let Operation::ProposeEvent {
        inputs,
        kind: vizier_rules::ProposalKind::Draw,
    } = &program.operations[tail + 1]
    else {
        return None;
    };
    let player = *inputs.first()?;
    let then_operations = program.operations[tail..tail + 2].to_vec();
    program.operations.truncate(tail);
    program
        .operations
        .extend(guard(player, next, *minimum, then_operations, Vec::new())?);
    program.operations.push(Operation::Return);
    program.required_capabilities.insert(Capability::StateQuery);
    Some(program)
}

pub(super) fn primary_spec(spec: &AbilitySpec) -> Option<AbilitySpec> {
    let EffectSpec::Conditional {
        condition: EffectCondition::ControllerDistinctCreaturePowersAtLeast(_),
        effect,
        otherwise: None,
    } = spec.effects.last()?
    else {
        return None;
    };
    let mut ordinary = spec.clone();
    *ordinary.effects.last_mut()? = effect.as_ref().clone();
    crate::compiler::spell_cantrip::primary_spec(&ordinary)
}

pub(super) fn guard(
    player: Register,
    start: u16,
    minimum: i64,
    then_operations: Vec<Operation>,
    else_operations: Vec<Operation>,
) -> Option<Vec<Operation>> {
    let count = Register::new(start, ValueType::Int);
    let bound = Register::new(start.checked_add(1)?, ValueType::Int);
    let holds = Register::new(start.checked_add(2)?, ValueType::Bool);
    Some(vec![
        Operation::Query {
            out: count,
            kind: QueryKind::ControlledCreatureDistinctPowerCount,
            inputs: vec![player],
        },
        Operation::ConstInt {
            out: bound,
            value: minimum,
        },
        Operation::CompareInt {
            out: holds,
            left: count,
            right: bound,
            comparison: IntegerComparison::GreaterThanOrEqual,
        },
        Operation::If {
            condition: holds,
            then_operations,
            else_operations,
        },
    ])
}

#[cfg(test)]
#[path = "compiler_coven_tests.rs"]
pub(crate) mod tests;

//! Compose existing effect programs with a captured casting-payment guard.
use super::{EffectCondition, EffectSpec, has_payment_condition};
use crate::AbilitySpec;
use vizier_rules::{IntegerComparison, Operation, Program, ProgramKind, Register, ValueType};

pub(crate) fn lower(spec: &AbilitySpec) -> Option<Program> {
    if spec.kind != crate::AbilityKind::Triggered || !has_payment_condition(&spec.effects) {
        return None;
    }
    let mut program = Program {
        version: vizier_rules::IR_VERSION,
        continuation_version: vizier_rules::CONTINUATION_VERSION,
        kind: ProgramKind::TriggerResolution,
        parameters: Vec::new(),
        captures: Vec::new(),
        required_capabilities: std::collections::BTreeSet::new(),
        operations: Vec::new(),
    };
    let mut roles = std::collections::BTreeMap::new();
    let mut next = 0_u16;
    // An integer parameter always binds the captured observation, never a live spell query.
    let paid = Register::new(next, ValueType::Int);
    next += 1;
    program.parameters.push(paid);
    for effect in &spec.effects {
        let operations = if let EffectSpec::Conditional {
            condition,
            effect,
            otherwise,
        } = effect
        {
            let EffectCondition::TriggeringSpellManaSpentAtLeast(minimum) = condition.unnegated()
            else {
                return None;
            };
            let threshold = Register::new(next, ValueType::Int);
            let holds = Register::new(next.checked_add(1)?, ValueType::Bool);
            next = next.checked_add(2)?;
            let then_operations = leaf(spec, effect, &mut program, &mut next, &mut roles)?;
            let else_operations = if let Some(effect) = otherwise {
                leaf(spec, effect, &mut program, &mut next, &mut roles)?
            } else {
                Vec::new()
            };
            let (then_operations, else_operations) = if matches!(condition, EffectCondition::Not(_))
            {
                (else_operations, then_operations)
            } else {
                (then_operations, else_operations)
            };
            vec![
                Operation::ConstInt {
                    out: threshold,
                    value: i64::from(*minimum),
                },
                Operation::CompareInt {
                    out: holds,
                    left: paid,
                    right: threshold,
                    comparison: IntegerComparison::GreaterThanOrEqual,
                },
                Operation::If {
                    condition: holds,
                    then_operations,
                    else_operations,
                },
            ]
        } else {
            leaf(spec, effect, &mut program, &mut next, &mut roles)?
        };
        program.operations.extend(operations);
    }
    program.operations.push(Operation::Return);
    Some(program)
}

fn leaf(
    spec: &AbilitySpec,
    effect: &EffectSpec,
    parent: &mut Program,
    next: &mut u16,
    roles: &mut std::collections::BTreeMap<(ValueType, bool), Register>,
) -> Option<Vec<Operation>> {
    let mut one = spec.clone();
    one.effects = vec![effect.clone()];
    let mut leaf = if let Some(program) = crate::compiler_source_power_mana::lower(effect) {
        program
    } else {
        crate::compiler::lower_spec(&one)
    };
    if !leaf.captures.is_empty()
        || leaf
            .parameters
            .iter()
            .any(|p| p.value_type == ValueType::Int)
    {
        return None;
    }
    let size = crate::compiler::spell_cantrip::next_register_index(&leaf)?;
    let offset = *next;
    *next = next.checked_add(size)?;
    let mut bindings = std::collections::BTreeMap::new();
    for parameter in &leaf.parameters {
        // Source objects/targets, controller, ability and selected player retain their roles.
        let target = leaf.operations.iter().any(
            |op| matches!(op, Operation::ValidateTarget { target, .. } if target == parameter),
        );
        let role = (parameter.value_type, target);
        let shared = roles.get(&role);
        let value = if let Some(shared) = shared {
            *shared
        } else {
            let value = Register::new(parameter.index.checked_add(offset)?, parameter.value_type);
            parent.parameters.push(value);
            roles.insert(role, value);
            value
        };
        bindings.insert(parameter.index, value);
    }
    crate::compiler_program_remap::operations(
        &mut leaf.operations,
        &|reg| {
            bindings
                .get(&reg.index)
                .copied()
                .unwrap_or(Register::new(reg.index + offset, reg.value_type))
        },
        offset,
    );
    if leaf.operations.pop()? != Operation::Return {
        return None;
    }
    parent
        .required_capabilities
        .extend(leaf.required_capabilities);
    Some(leaf.operations)
}

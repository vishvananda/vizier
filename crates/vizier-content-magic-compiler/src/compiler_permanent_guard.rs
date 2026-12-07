//! Leading permanent-control guards compose selection with ordinary destruction.
use crate::{AbilityAst, AbilitySpec, EffectCondition, EffectSpec};
use vizier_rules::{Capability, IntegerComparison, Operation, Program, QueryKind, ValueType};

pub(super) fn guard_destroy(
    ast: AbilityAst,
    condition: EffectCondition,
) -> Option<(AbilityAst, &'static str, &'static str)> {
    let AbilityAst::SpellEffects(mut spell) = ast else {
        return None;
    };
    let [effect @ EffectSpec::DestroyObject { .. }] = spell.effects.as_mut_slice() else {
        return None;
    };
    *effect = EffectSpec::Conditional {
        condition,
        effect: Box::new(effect.clone()),
        otherwise: None,
    };
    Some((
        AbilityAst::SpellEffects(spell),
        "spell.permanent_guard_destroy",
        "destroy.permanent_guard",
    ))
}

pub(super) fn lower(spec: &AbilitySpec) -> Option<Program> {
    if spec.kind != crate::AbilityKind::Spell {
        return None;
    }
    let [
        EffectSpec::Conditional {
            condition: EffectCondition::ObjectSetNonEmpty(selector),
            effect,
            otherwise: None,
        },
    ] = spec.effects.as_slice()
    else {
        return None;
    };
    if !matches!(effect.as_ref(), EffectSpec::DestroyObject { .. }) {
        return None;
    }
    let mut ordinary = spec.clone();
    ordinary.effects = vec![*effect.clone()];
    let mut program = crate::compiler::lower_one_effect_spec(&ordinary)?;
    let mut registers = crate::compiler_object_set::RegisterAllocator::at(
        crate::compiler::spell_cantrip::next_register_index(&program)?,
    );
    let player = program
        .parameters
        .iter()
        .find(|p| p.value_type == ValueType::Player)
        .copied()
        .unwrap_or_else(|| {
            let player = registers.next(ValueType::Player);
            program.parameters.push(player);
            player
        });
    let (mut operations, objects) = crate::compiler_object_set::select_objects(
        selector,
        None,
        Some((crate::EffectRecipient::AbilityController, player)),
        &mut registers,
    )?;
    let count = registers.next(ValueType::Int);
    let zero = registers.next(ValueType::Int);
    let holds = registers.next(ValueType::Bool);
    if program.operations.pop()? != Operation::Return {
        return None;
    }
    operations.extend([
        Operation::Query {
            out: count,
            kind: QueryKind::ObjectSetSize,
            inputs: vec![objects],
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
            then_operations: program.operations,
            else_operations: Vec::new(),
        },
        Operation::Return,
    ]);
    program.operations = operations;
    program
        .required_capabilities
        .extend([Capability::RegionQuery, Capability::CandidateSelection]);
    Some(program)
}

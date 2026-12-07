use std::collections::BTreeSet;

use vizier_rules::{
    CONTINUATION_VERSION, Capability, IR_VERSION, Operation, Program, ProgramKind, ProposalKind,
    Register, ValueType,
};

use crate::ability_spec::ObjectCountConsumer;
use crate::{
    AbilityAst, AbilityKind, AbilitySpec, EffectRecipient, EffectSpec, NumberExpr,
    TargetSpecPredicate,
};

pub(crate) fn append_scry(
    spell: AbilityAst,
    count: u16,
) -> Option<(AbilityAst, &'static str, &'static str)> {
    let AbilityAst::SpellEffects(mut spell) = spell else {
        return None;
    };
    let [target] = spell.targets.as_slice() else {
        return None;
    };
    let [damage] = spell.effects.as_slice() else {
        return None;
    };
    if !valid_damage(damage, &target.predicate) {
        return None;
    }
    spell
        .effects
        .push(crate::compiler_ordered_zones::scry_effect(count));
    Some((
        AbilityAst::SpellEffects(spell),
        "spell.targeted_damage_then_scry",
        "damage.targeted_then_scry",
    ))
}

fn valid_damage(damage: &EffectSpec, target: &TargetSpecPredicate) -> bool {
    match damage {
        EffectSpec::CountedObjects {
            consumer: ObjectCountConsumer::DamageTarget,
            ..
        } => true,
        EffectSpec::Primitive(crate::EffectPrimitive::DealDamage {
            kind: (),
            amount: NumberExpr::Constant(_),
            recipient: EffectRecipient::Target,
        }) => matches!(
            target,
            TargetSpecPredicate::Any | TargetSpecPredicate::CreatureOrPlaneswalker
        ),
        _ => false,
    }
}

pub(crate) fn lower(spec: &AbilitySpec) -> Option<Program> {
    let [target_spec] = spec.targets.as_slice() else {
        return None;
    };
    let [damage, scry] = spec.effects.as_slice() else {
        return None;
    };
    if spec.kind != AbilityKind::Spell
        || target_spec.minimum != 1
        || target_spec.maximum != 1
        || !target_spec.distinct
        || !valid_damage(damage, &target_spec.predicate)
    {
        return None;
    }
    let count = crate::compiler_ordered_zones::scry_count(scry)?;
    let EffectSpec::Primitive(crate::EffectPrimitive::DealDamage {
        amount: NumberExpr::Constant(damage),
        ..
    }) = damage
    else {
        return crate::compiler_program_sequence::sequence_effects(spec);
    };
    let target = Register::new(0, ValueType::Target);
    let controller = Register::new(1, ValueType::Player);
    let damage_amount = Register::new(2, ValueType::Int);
    let library = Register::new(3, ValueType::Region);
    let count_register = Register::new(4, ValueType::Int);
    let mut program = Program {
        version: IR_VERSION,
        continuation_version: CONTINUATION_VERSION,
        kind: ProgramKind::Resolution,
        parameters: vec![target, controller],
        captures: Vec::new(),
        required_capabilities: BTreeSet::from([
            Capability::TargetValidation,
            Capability::DamageProposal,
        ]),
        operations: vec![
            Operation::ValidateTarget {
                target,
                target_spec: 1,
            },
            Operation::ConstInt {
                out: damage_amount,
                value: *damage,
            },
            Operation::ProposeEvent {
                kind: ProposalKind::Damage,
                inputs: vec![target, damage_amount],
            },
        ],
    };
    crate::compiler_ordered_zones::append_scry(
        &mut program,
        controller,
        [library, count_register],
        count,
        0,
    );
    program.operations.push(Operation::Return);
    Some(program)
}

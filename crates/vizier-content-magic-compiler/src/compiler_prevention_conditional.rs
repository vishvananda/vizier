use std::collections::BTreeSet;

use vizier_rules::{
    ActionKind, CONTINUATION_VERSION, Capability, IR_VERSION, Operation, Program, ProgramKind,
    Register, ValueType,
};

use crate::{
    AbilitySpec, DamagePreventionAmount, DamagePreventionRider, DamagePreventionSubject,
    DamageSourceSpec, EffectCondition, EffectRecipient, EffectSpec, ManaColor, NumberExpr,
    PreventedDamageKind,
};

pub(super) fn lower_conditional_prevention(spec: &AbilitySpec) -> Option<Program> {
    let [
        EffectSpec::Conditional {
            condition: EffectCondition::TargetIsGreenCreature,
            effect,
            otherwise: Some(otherwise),
        },
    ] = spec.effects.as_slice()
    else {
        return None;
    };
    let EffectSpec::Primitive(crate::EffectPrimitive::PreventDamage {
        amount: DamagePreventionAmount::Next(NumberExpr::Constant(upgraded)),
        subject: DamagePreventionSubject::Recipient(EffectRecipient::Target),
        source: DamageSourceSpec::Any,
        kind: PreventedDamageKind::Any,
        rider: DamagePreventionRider::None,
    }) = effect.as_ref()
    else {
        return None;
    };
    let EffectSpec::Primitive(crate::EffectPrimitive::PreventDamage {
        amount: DamagePreventionAmount::Next(NumberExpr::Constant(normal)),
        subject: DamagePreventionSubject::Recipient(EffectRecipient::Target),
        source: DamageSourceSpec::Any,
        kind: PreventedDamageKind::Any,
        rider: DamagePreventionRider::None,
    }) = otherwise.as_ref()
    else {
        return None;
    };
    if *normal <= 0 || *upgraded <= 0 {
        return None;
    }
    let target = Register::new(0, ValueType::Target);
    let normal_register = Register::new(1, ValueType::Int);
    let upgraded_register = Register::new(2, ValueType::Int);
    let types = Register::new(3, ValueType::Int);
    let colors = Register::new(4, ValueType::Int);
    let condition = Register::new(5, ValueType::Bool);
    Some(Program {
        version: IR_VERSION,
        continuation_version: CONTINUATION_VERSION,
        kind: ProgramKind::Resolution,
        parameters: vec![target],
        captures: Vec::new(),
        required_capabilities: BTreeSet::from([
            Capability::TargetValidation,
            Capability::StateQuery,
            Capability::CoreAction(ActionKind::CreatePreventionShield),
        ]),
        operations: vec![
            Operation::ValidateTarget {
                target,
                target_spec: 1,
            },
            Operation::ConstInt {
                out: normal_register,
                value: *normal,
            },
            Operation::ConstInt {
                out: upgraded_register,
                value: *upgraded,
            },
            Operation::ConstInt {
                out: types,
                value: i64::from(crate::PermanentType::Creature.runtime_bit()),
            },
            Operation::ConstInt {
                out: colors,
                value: i64::from(ManaColor::Green.runtime_bit()),
            },
            Operation::Query {
                out: condition,
                kind: vizier_rules::QueryKind::TargetMatchesCharacteristics,
                inputs: vec![target, types, colors],
            },
            Operation::If {
                condition,
                then_operations: vec![Operation::ApplyAction {
                    kind: ActionKind::CreatePreventionShield,
                    inputs: vec![target, upgraded_register],
                    continuation_slot: None,
                    item_bound: 1,
                }],
                else_operations: vec![Operation::ApplyAction {
                    kind: ActionKind::CreatePreventionShield,
                    inputs: vec![target, normal_register],
                    continuation_slot: None,
                    item_bound: 1,
                }],
            },
            Operation::Return,
        ],
    })
}

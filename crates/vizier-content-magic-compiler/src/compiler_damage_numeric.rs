//! Lower fixed and chosen-X targeted damage through ordinary proposals.
use crate::{EffectRecipient, EffectSpec, NumberExpr, NumberVariable, TargetSpec};
use std::collections::BTreeSet;
use vizier_rules::{
    CONTINUATION_VERSION, Capability, IR_VERSION, Operation, Program, ProgramKind, ProposalKind,
    Register, ValueType,
};

pub(super) fn lower(effects: &[EffectSpec], target_spec: &TargetSpec) -> Option<Program> {
    if target_spec.minimum != 1 || target_spec.maximum != 1 || !target_spec.distinct {
        return None;
    }
    let [
        EffectSpec::Primitive(crate::EffectPrimitive::DealDamage {
            kind: (),
            amount: NumberExpr::Variable(NumberVariable::ChosenX),
            recipient: EffectRecipient::Target,
        }),
        remaining @ ..,
    ] = effects
    else {
        return None;
    };
    let gains_life = match remaining {
        [] => false,
        [
            EffectSpec::Primitive(crate::EffectPrimitive::LifeGain {
                amount: NumberExpr::Variable(NumberVariable::ChosenX),
                recipient: EffectRecipient::AbilityController,
            }),
        ] => true,
        _ => return None,
    };
    let target = Register::new(0, ValueType::Target);
    let controller = Register::new(1, ValueType::Player);
    let amount = Register::new(if gains_life { 2 } else { 1 }, ValueType::Int);
    let mut parameters = vec![target];
    let mut required_capabilities =
        BTreeSet::from([Capability::TargetValidation, Capability::DamageProposal]);
    if gains_life {
        parameters.push(controller);
        required_capabilities.insert(Capability::LifeChangeProposal);
    }
    parameters.push(amount);
    let mut operations = vec![
        Operation::ValidateTarget {
            target,
            target_spec: 1,
        },
        Operation::ProposeEvent {
            kind: ProposalKind::Damage,
            inputs: vec![target, amount],
        },
    ];
    if gains_life {
        operations.push(Operation::ProposeEvent {
            kind: ProposalKind::LifeChange,
            inputs: vec![controller, amount],
        });
    }
    operations.push(Operation::Return);
    Some(Program {
        version: IR_VERSION,
        continuation_version: CONTINUATION_VERSION,
        kind: ProgramKind::Resolution,
        parameters,
        captures: Vec::new(),
        required_capabilities,
        operations,
    })
}

pub(super) fn lower_simple_target_damage(
    effects: &[EffectSpec],
    target_spec: &TargetSpec,
) -> Option<Program> {
    if target_spec.minimum == 0
        || target_spec.minimum != target_spec.maximum
        || !target_spec.distinct
    {
        return None;
    }
    if let [
        EffectSpec::Primitive(crate::EffectPrimitive::DealDamage {
            kind: (),
            amount: NumberExpr::Variable(NumberVariable::ChosenX),
            recipient: EffectRecipient::TargetCannotBePreventedOrRedirectedIfCreature,
        }),
    ] = effects
        && target_spec.maximum == 1
    {
        return Some(super::unpreventable_creature_damage_program());
    }
    let (amount, controller_amount) = match effects {
        [
            EffectSpec::Primitive(crate::EffectPrimitive::DealDamage {
                kind: (),
                amount: NumberExpr::Constant(amount),
                recipient: EffectRecipient::Target,
            }),
        ] => (*amount, None),
        [
            EffectSpec::Primitive(crate::EffectPrimitive::DealDamage {
                kind: (),
                amount: NumberExpr::Constant(amount),
                recipient: EffectRecipient::Target,
            }),
            EffectSpec::Primitive(crate::EffectPrimitive::DealDamage {
                kind: (),
                amount: NumberExpr::Constant(controller_amount),
                recipient: EffectRecipient::AbilityController,
            }),
        ] => (*amount, Some(*controller_amount)),
        _ => return None,
    };
    if target_spec.maximum == 1 {
        Some(crate::compiler_effects::targeted_damage(
            amount,
            controller_amount,
        ))
    } else if controller_amount.is_none() {
        Some(crate::compiler_effects::multi_targeted_damage(
            amount,
            u32::from(target_spec.maximum),
        ))
    } else {
        None
    }
}

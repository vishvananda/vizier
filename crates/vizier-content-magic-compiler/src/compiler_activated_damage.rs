use std::collections::BTreeSet;

use vizier_rules::{
    CONTINUATION_VERSION, Capability, IR_VERSION, Operation, Program, ProgramKind, ProposalKind,
    Register, ValueType,
};

use crate::{EffectRecipient, EffectSpec, NumberExpr};

pub(super) fn lower(spec: &crate::AbilitySpec) -> Option<Program> {
    let [target_spec] = spec.targets.as_slice() else {
        return None;
    };
    if target_spec.minimum != 1 || target_spec.maximum != 1 || !target_spec.distinct {
        return None;
    }
    let [
        EffectSpec::Primitive(crate::EffectPrimitive::DealDamage {
            kind: (),
            amount: NumberExpr::Constant(target_amount),
            recipient: EffectRecipient::Target,
        }),
        EffectSpec::Primitive(crate::EffectPrimitive::DealDamage {
            kind: (),
            amount: NumberExpr::Constant(source_amount),
            recipient: EffectRecipient::Source,
        }),
    ] = spec.effects.as_slice()
    else {
        return None;
    };
    let source = Register::new(0, ValueType::Object);
    let target = Register::new(1, ValueType::Target);
    let source_target = Register::new(2, ValueType::Target);
    let target_amount_register = Register::new(3, ValueType::Int);
    let source_amount_register = Register::new(4, ValueType::Int);
    Some(Program {
        version: IR_VERSION,
        continuation_version: CONTINUATION_VERSION,
        kind: ProgramKind::Resolution,
        parameters: vec![source, target],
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
            Operation::AsTarget {
                out: source_target,
                input: source,
            },
            Operation::ConstInt {
                out: target_amount_register,
                value: *target_amount,
            },
            Operation::ProposeEvent {
                kind: ProposalKind::Damage,
                inputs: vec![target, target_amount_register],
            },
            Operation::ConstInt {
                out: source_amount_register,
                value: *source_amount,
            },
            Operation::ProposeEvent {
                kind: ProposalKind::Damage,
                inputs: vec![source_target, source_amount_register],
            },
            Operation::Return,
        ],
    })
}

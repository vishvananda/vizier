use std::collections::BTreeSet;

use vizier_rules::{
    ActionKind, CONTINUATION_VERSION, Capability, IR_VERSION, Operation, Program, ProgramKind,
    ProposalKind, QueryKind, Register, ValueType,
};

pub(super) fn lower_destroy_target_snow_rider(spec: &crate::AbilitySpec) -> Option<Program> {
    if spec.kind != crate::AbilityKind::Spell {
        return None;
    }
    let [_target_spec] = spec.targets.as_slice() else {
        return None;
    };
    let [
        crate::EffectSpec::DestroyObject {
            recipient: crate::EffectRecipient::Target,
            regeneration_allowed,
        },
        crate::EffectSpec::Conditional {
            condition: crate::EffectCondition::TargetIsSnow,
            effect,
            otherwise: None,
        },
    ] = spec.effects.as_slice()
    else {
        return None;
    };
    let rider = match effect.as_ref() {
        crate::EffectSpec::Primitive(crate::EffectPrimitive::DealDamage {
            kind: (),
            amount: crate::NumberExpr::Constant(1),
            recipient: crate::EffectRecipient::TargetController,
        }) => SnowLandRider::Damage,
        crate::EffectSpec::Primitive(crate::EffectPrimitive::LifeGain {
            amount: crate::NumberExpr::Constant(1),
            recipient: crate::EffectRecipient::AbilityController,
        }) => SnowLandRider::Life,
        _ => return None,
    };
    Some(destroy_then_if_snow(*regeneration_allowed, rider, 1))
}

pub(crate) fn destroy_then_if_snow(
    regeneration_allowed: bool,
    rider: SnowLandRider,
    quantity: i64,
) -> Program {
    let target = Register::new(0, ValueType::Target);
    let controller = Register::new(1, ValueType::Player);
    let snow = Register::new(2, ValueType::Bool);
    let amount = Register::new(3, ValueType::Int);
    let regeneration = Register::new(4, ValueType::Bool);
    let mut operations = vec![
        Operation::ValidateTarget {
            target,
            target_spec: 1,
        },
        Operation::Query {
            out: snow,
            kind: QueryKind::TargetIsSnow,
            inputs: vec![target],
        },
    ];
    if rider == SnowLandRider::Damage {
        operations.push(Operation::Query {
            out: controller,
            kind: QueryKind::TargetController,
            inputs: vec![target],
        });
    }
    operations.extend([
        Operation::ConstInt {
            out: amount,
            value: quantity,
        },
        Operation::ConstBool {
            out: regeneration,
            value: regeneration_allowed,
        },
        Operation::ApplyAction {
            kind: ActionKind::DestroyObject,
            inputs: vec![target, regeneration],
            continuation_slot: None,
            item_bound: 1,
        },
        Operation::If {
            condition: snow,
            then_operations: vec![Operation::ProposeEvent {
                kind: rider.proposal_kind(),
                inputs: vec![controller, amount],
            }],
            else_operations: Vec::new(),
        },
        Operation::Return,
    ]);
    let mut required_capabilities = BTreeSet::from([
        Capability::TargetValidation,
        Capability::StateQuery,
        Capability::CoreAction(ActionKind::DestroyObject),
    ]);
    required_capabilities.insert(rider.capability());
    Program {
        version: IR_VERSION,
        continuation_version: CONTINUATION_VERSION,
        kind: ProgramKind::Resolution,
        parameters: if rider == SnowLandRider::Damage {
            vec![target]
        } else {
            vec![target, controller]
        },
        captures: Vec::new(),
        required_capabilities,
        operations,
    }
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub(crate) enum SnowLandRider {
    Damage,
    Life,
}

impl SnowLandRider {
    const fn proposal_kind(self) -> ProposalKind {
        match self {
            Self::Damage => ProposalKind::Damage,
            Self::Life => ProposalKind::LifeChange,
        }
    }

    const fn capability(self) -> Capability {
        match self {
            Self::Damage => Capability::DamageProposal,
            Self::Life => Capability::LifeChangeProposal,
        }
    }
}

//! One ordered spell, retaining the target's controller before destruction.
use crate::{AbilityKind, AbilitySpec, EffectCondition, EffectRecipient, EffectSpec, NumberExpr};
use vizier_rules::{
    ActionKind, Capability, Operation, Program, ProposalKind, QueryKind, Register, ValueType,
};

pub(super) fn lower(spec: &AbilitySpec) -> Option<Program> {
    if spec.kind != AbilityKind::Spell || spec.targets.len() != 1 {
        return None;
    }
    let [
        EffectSpec::DestroyObject {
            recipient: EffectRecipient::Target,
            regeneration_allowed,
        },
        EffectSpec::Conditional {
            condition: EffectCondition::SourceControllerGainedLifeThisTurn,
            effect,
            otherwise: None,
        },
    ] = spec.effects.as_slice()
    else {
        return None;
    };
    let EffectSpec::LoseLife {
        amount: NumberExpr::Constant(amount),
        recipient: EffectRecipient::TargetController,
    } = effect.as_ref()
    else {
        return None;
    };
    let target = Register::new(0, ValueType::Target);
    let controller = Register::new(1, ValueType::Player);
    let affected = Register::new(2, ValueType::Player);
    let regeneration = Register::new(3, ValueType::Bool);
    let holds = Register::new(4, ValueType::Bool);
    let delta = Register::new(5, ValueType::Int);
    Some(Program {
        version: vizier_rules::IR_VERSION,
        continuation_version: vizier_rules::CONTINUATION_VERSION,
        kind: vizier_rules::ProgramKind::Resolution,
        parameters: vec![target, controller],
        captures: Vec::new(),
        required_capabilities: [
            Capability::TargetValidation,
            Capability::StateQuery,
            Capability::CoreAction(ActionKind::DestroyObject),
            Capability::LifeChangeProposal,
        ]
        .into(),
        operations: vec![
            Operation::ValidateTarget {
                target,
                target_spec: 1,
            },
            Operation::Query {
                out: affected,
                kind: QueryKind::TargetController,
                inputs: vec![target],
            },
            Operation::ConstBool {
                out: regeneration,
                value: *regeneration_allowed,
            },
            Operation::ApplyAction {
                kind: ActionKind::DestroyObject,
                inputs: vec![target, regeneration],
                continuation_slot: None,
                item_bound: 1,
            },
            Operation::Query {
                out: holds,
                kind: QueryKind::PlayerGainedLifeThisTurn,
                inputs: vec![controller],
            },
            Operation::If {
                condition: holds,
                then_operations: vec![
                    Operation::ConstInt {
                        out: delta,
                        value: amount.checked_neg()?,
                    },
                    Operation::ProposeEvent {
                        kind: ProposalKind::LifeChange,
                        inputs: vec![affected, delta],
                    },
                ],
                else_operations: Vec::new(),
            },
            Operation::Return,
        ],
    })
}

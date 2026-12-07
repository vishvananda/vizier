//! Gift conditions share the printed promise fact, including target restrictions.
use crate::{EffectCondition, EffectSpec};
use vizier_rules::{Capability, Operation, Program, ProposalKind, QueryKind, Register, ValueType};

pub(super) fn lower(spec: &crate::AbilitySpec) -> Option<Program> {
    let (last, base) = spec.effects.split_last()?;
    let EffectSpec::Conditional {
        condition,
        effect,
        otherwise: None,
    } = last
    else {
        return None;
    };
    let positive = match condition {
        EffectCondition::GiftWasPromised => true,
        EffectCondition::Not(inner) if **inner == EffectCondition::GiftWasPromised => false,
        _ => return None,
    };
    let mut ordinary = spec.clone();
    ordinary.effects = base.to_vec();
    let mut program = crate::compiler::lower_spec(&ordinary);
    let next = crate::compiler_schedule::plan::maximum_register_index(&program) + 1;
    let promised = Register::new(next, ValueType::Bool);
    let operations = match &**effect {
        EffectSpec::LoseLife {
            amount: crate::NumberExpr::Constant(amount),
            recipient: crate::EffectRecipient::AbilityController,
        } => {
            let player = Register::new(next + 1, ValueType::Player);
            let delta = Register::new(next + 2, ValueType::Int);
            program.parameters.push(player);
            program
                .required_capabilities
                .insert(Capability::LifeChangeProposal);
            vec![
                Operation::ConstInt {
                    out: delta,
                    value: amount.checked_neg()?,
                },
                Operation::ProposeEvent {
                    kind: ProposalKind::LifeChange,
                    inputs: vec![player, delta],
                },
            ]
        }
        EffectSpec::StaticEffectDiscardMayTopdeck(
            crate::StaticRuleEffect::PlayersCantCastSpells,
        ) => {
            let ability = Register::new(next + 1, ValueType::Ability);
            let duration = Register::new(next + 2, ValueType::Duration);
            program.parameters.push(ability);
            program.required_capabilities.insert(Capability::CoreAction(
                vizier_rules::ActionKind::CreateContinuousEffect,
            ));
            vec![
                Operation::ConstDuration {
                    out: duration,
                    value: vizier_rules::DurationKind::UntilEndOfTurn,
                },
                Operation::ApplyAction {
                    kind: vizier_rules::ActionKind::CreateContinuousEffect,
                    inputs: vec![ability, duration],
                    continuation_slot: None,
                    item_bound: 1,
                },
            ]
        }
        _ => return None,
    };
    program.required_capabilities.insert(Capability::StateQuery);
    program.operations.pop();
    program.operations.extend([
        Operation::Query {
            out: promised,
            kind: QueryKind::GiftWasPromised,
            inputs: Vec::new(),
        },
        Operation::If {
            condition: promised,
            then_operations: if positive {
                operations.clone()
            } else {
                Vec::new()
            },
            else_operations: if positive { Vec::new() } else { operations },
        },
        Operation::Return,
    ]);
    Some(program)
}

/// The retained query contribution is installed through the shared continuous-effect action.
pub(super) fn contributions(spec: &crate::AbilitySpec) -> Option<Vec<Program>> {
    fn is_prohibition(effect: &EffectSpec) -> bool {
        match effect {
            EffectSpec::StaticEffectDiscardMayTopdeck(
                crate::StaticRuleEffect::PlayersCantCastSpells,
            ) => true,
            EffectSpec::Conditional { effect, .. } => is_prohibition(effect),
            _ => false,
        }
    }
    spec.effects.iter().any(is_prohibition).then(|| {
        vec![crate::compiler_effects::constant_restriction_program(
            Vec::new(),
            vizier_rules::RestrictionKind::PlayersCantCastSpells,
        )]
    })
}

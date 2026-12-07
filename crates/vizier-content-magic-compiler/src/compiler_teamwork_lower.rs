//! Branch on this spell's locked additional-cost history, using ordinary IR effects.
use crate::{AbilitySpec, EffectCondition, EffectRecipient, EffectSpec, NumberExpr};
use vizier_rules::{Capability, Operation, Program, ProposalKind, QueryKind, Register, ValueType};

pub(crate) fn primary(spec: &AbilitySpec) -> Option<AbilitySpec> {
    let EffectSpec::Conditional {
        condition: EffectCondition::SpellUsedTeamwork,
        otherwise: None,
        ..
    } = spec.effects.last()?
    else {
        return None;
    };
    let mut ordinary = spec.clone();
    ordinary.effects.pop();
    (!ordinary.effects.is_empty()).then_some(ordinary)
}

pub(crate) fn lower(spec: &AbilitySpec) -> Option<Program> {
    let EffectSpec::Conditional {
        condition: EffectCondition::SpellUsedTeamwork,
        effect,
        otherwise,
    } = spec.effects.last()?
    else {
        return None;
    };
    if let Some(otherwise) = otherwise {
        if spec.effects.len() != 1 {
            return None;
        }
        let mut ordinary = spec.clone();
        ordinary.effects = vec![(**effect).clone()];
        let mut paid = crate::compiler::lower_spec(&ordinary);
        ordinary.effects = vec![(**otherwise).clone()];
        let unpaid = crate::compiler::lower_spec(&ordinary);
        if paid.parameters != unpaid.parameters || paid.captures != unpaid.captures {
            return None;
        }
        let next = crate::compiler_schedule::plan::maximum_register_index(&paid)
            .max(crate::compiler_schedule::plan::maximum_register_index(
                &unpaid,
            ))
            .checked_add(1)?;
        let condition = Register::new(next, ValueType::Bool);
        paid.required_capabilities
            .extend(unpaid.required_capabilities);
        paid.required_capabilities.insert(Capability::StateQuery);
        paid.operations = vec![
            Operation::Query {
                out: condition,
                kind: QueryKind::SpellUsedTeamwork,
                inputs: vec![],
            },
            Operation::If {
                condition,
                then_operations: body(paid.operations)?,
                else_operations: body(unpaid.operations)?,
            },
            Operation::Return,
        ];
        return Some(paid);
    }
    let ordinary = primary(spec)?;
    let mut program = crate::compiler::lower_spec(&ordinary);
    if program.operations == [Operation::Return] {
        return None;
    }
    let mut next =
        crate::compiler_schedule::plan::maximum_register_index(&program).checked_add(1)?;
    let condition = take(&mut next, ValueType::Bool)?;
    let bonus = bonus(&mut program, effect, &mut next)?;
    program.required_capabilities.insert(Capability::StateQuery);
    if program.operations.pop()? != Operation::Return {
        return None;
    }
    program.operations.extend([
        Operation::Query {
            out: condition,
            kind: QueryKind::SpellUsedTeamwork,
            inputs: vec![],
        },
        Operation::If {
            condition,
            then_operations: bonus,
            else_operations: vec![],
        },
        Operation::Return,
    ]);
    Some(program)
}

fn take(next: &mut u16, kind: ValueType) -> Option<Register> {
    let register = Register::new(*next, kind);
    *next = next.checked_add(1)?;
    Some(register)
}

fn body(mut operations: Vec<Operation>) -> Option<Vec<Operation>> {
    (operations.pop()? == Operation::Return).then_some(operations)
}

fn bonus(program: &mut Program, effect: &EffectSpec, next: &mut u16) -> Option<Vec<Operation>> {
    let (amount, proposal, recipient) = match effect {
        EffectSpec::Primitive(crate::EffectPrimitive::Draw {
            count: NumberExpr::Constant(amount),
            recipient,
        }) => (*amount, ProposalKind::Draw, *recipient),
        EffectSpec::Primitive(crate::EffectPrimitive::LifeGain {
            amount: NumberExpr::Constant(amount),
            recipient,
        }) => (*amount, ProposalKind::LifeChange, *recipient),
        EffectSpec::Primitive(crate::EffectPrimitive::DealDamage {
            amount: NumberExpr::Constant(amount),
            recipient: EffectRecipient::TargetController,
            ..
        }) => (
            *amount,
            ProposalKind::Damage,
            EffectRecipient::TargetController,
        ),
        _ => return None,
    };
    let count = take(next, ValueType::Int)?;
    let mut operations = vec![Operation::ConstInt {
        out: count,
        value: amount,
    }];
    let inputs = if recipient == EffectRecipient::TargetController {
        let target = *program
            .parameters
            .iter()
            .find(|register| register.value_type == ValueType::Target)?;
        let player = take(next, ValueType::Player)?;
        let recipient = take(next, ValueType::Target)?;
        operations.extend([
            Operation::Query {
                out: player,
                kind: QueryKind::TargetController,
                inputs: vec![target],
            },
            Operation::AsTarget {
                out: recipient,
                input: player,
            },
        ]);
        program
            .required_capabilities
            .insert(Capability::DamageProposal);
        vec![recipient, count]
    } else if recipient == EffectRecipient::AbilityController {
        let player = if let Some(player) = program
            .parameters
            .iter()
            .find(|register| register.value_type == ValueType::Player)
        {
            *player
        } else {
            let player = take(next, ValueType::Player)?;
            program.parameters.push(player);
            player
        };
        program
            .required_capabilities
            .insert(if proposal == ProposalKind::Draw {
                Capability::DrawProposal
            } else {
                Capability::LifeChangeProposal
            });
        vec![player, count]
    } else {
        return None;
    };
    operations.push(Operation::ProposeEvent {
        kind: proposal,
        inputs,
    });
    Some(operations)
}

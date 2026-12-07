//! Paid prowl guards compose ordinary effects; they never dispatch on a card.
use crate::{AbilityAst, AbilitySpec, EffectCondition, EffectRecipient, EffectSpec, NumberExpr};
use vizier_rules::{
    ActionKind, Capability, Operation, Program, ProposalKind, QueryKind, Register, ValueType,
};

pub(super) fn append(
    (ast, _, mechanic): (AbilityAst, &'static str, &'static str),
    effect: EffectSpec,
) -> Option<(AbilityAst, &'static str, &'static str)> {
    let AbilityAst::SpellEffects(mut spell) = ast else {
        return None;
    };
    spell.effects.push(EffectSpec::Conditional {
        condition: EffectCondition::SpellProwlPaid,
        effect: Box::new(effect),
        otherwise: None,
    });
    Some((
        AbilityAst::SpellEffects(spell),
        "spell.prowl_rider",
        mechanic,
    ))
}

pub(crate) fn primary(spec: &AbilitySpec) -> Option<AbilitySpec> {
    let EffectSpec::Conditional {
        condition: EffectCondition::SpellProwlPaid,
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

pub(super) fn lower(spec: &AbilitySpec) -> Option<Program> {
    let ordinary = primary(spec)?;
    let EffectSpec::Conditional { effect, .. } = spec.effects.last()? else {
        return None;
    };
    let mut program = crate::compiler::lower_spec(&ordinary);
    let next = crate::compiler_schedule::plan::maximum_register_index(&program).checked_add(1)?;
    let condition = Register::new(next, ValueType::Bool);
    let player = if let Some(player) = program
        .parameters
        .iter()
        .find(|p| p.value_type == ValueType::Player)
        .filter(|_| spec.targets.is_empty())
    {
        *player
    } else {
        // Targeted loss/gain has both target and controller player parameters.
        *program
            .parameters
            .iter()
            .rev()
            .find(|p| p.value_type == ValueType::Player)?
    };
    let operations = match effect.as_ref() {
        EffectSpec::Primitive(crate::EffectPrimitive::Draw {
            count: NumberExpr::Constant(count),
            recipient: EffectRecipient::AbilityController,
        }) => {
            let amount = Register::new(next.checked_add(1)?, ValueType::Int);
            program
                .required_capabilities
                .insert(Capability::DrawProposal);
            vec![
                Operation::ConstInt {
                    out: amount,
                    value: *count,
                },
                Operation::ProposeEvent {
                    kind: ProposalKind::Draw,
                    inputs: vec![player, amount],
                },
            ]
        }
        EffectSpec::GrantExtraTurn => {
            program
                .required_capabilities
                .insert(Capability::CoreAction(ActionKind::GrantExtraTurn));
            vec![Operation::ApplyAction {
                kind: ActionKind::GrantExtraTurn,
                inputs: vec![player],
                continuation_slot: None,
                item_bound: 1,
            }]
        }
        _ => return None,
    };
    if program.operations.pop()? != Operation::Return {
        return None;
    }
    program.required_capabilities.insert(Capability::StateQuery);
    program.operations.extend([
        Operation::Query {
            out: condition,
            kind: QueryKind::SpellProwlPaid,
            inputs: vec![],
        },
        Operation::If {
            condition,
            then_operations: operations,
            else_operations: vec![],
        },
        Operation::Return,
    ]);
    Some(program)
}

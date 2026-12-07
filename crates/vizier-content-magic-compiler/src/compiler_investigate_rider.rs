//! Composes an ordinary spell instruction with its trailing Investigate action.

use crate::{AbilityAst, AbilityKind, AbilitySpec, EffectSpec};
use vizier_rules::{
    Capability, Operation, Program, ProgramKind, ProposalKind, Register, ValueType,
};

const SYNTAX: &str = "spell.investigate_rider";
const MECHANIC: &str = "object.investigate_rider";

fn append_investigate(primary: AbilityAst, rider: AbilityAst) -> Option<AbilityAst> {
    let AbilityAst::SpellEffects(mut primary) = primary else {
        return None;
    };
    let AbilityAst::SpellEffects(rider) = rider else {
        return None;
    };
    if primary.mode_choice.is_some()
        || !rider.targets.is_empty()
        || rider.mode_choice.is_some()
        || rider.duration.is_some()
        || rider.effects.len() != 1
        || !supported_primary(&primary.effects)
        || !matches!(rider.effects.first(), Some(EffectSpec::CreateToken { token, .. }) if is_clue(token))
    {
        return None;
    }
    primary.effects.extend(rider.effects);
    Some(AbilityAst::SpellEffects(primary))
}

pub(super) fn investigate_rider(
    primary: AbilityAst,
    rider: AbilityAst,
) -> Option<(AbilityAst, &'static str, &'static str)> {
    Some((append_investigate(primary, rider)?, SYNTAX, MECHANIC))
}

fn supported_primary(effects: &[EffectSpec]) -> bool {
    if crate::compiler_tap_next_untap::is_pair(effects) {
        return true;
    }
    match effects {
        [
            EffectSpec::CreateToken {
                count: crate::ResolutionNumberExpression::Constant(1),
                token,
            },
        ] => !is_clue(token),
        [
            EffectSpec::DestroyObject {
                recipient: crate::EffectRecipient::Target,
                ..
            }
            | EffectSpec::Pump {
                recipient: crate::EffectRecipient::Target,
                ..
            }
            | EffectSpec::SetTapped {
                tapped: true,
                recipient: crate::EffectRecipient::Target | crate::EffectRecipient::AnnouncedTargets,
            },
        ]
        | [
            EffectSpec::Pump {
                recipient: crate::EffectRecipient::Target,
                ..
            },
            EffectSpec::GrantKeyword {
                recipient: crate::EffectRecipient::Target,
                ..
            },
        ] => true,
        _ => false,
    }
}

fn is_clue(token: &crate::TokenSpec) -> bool {
    crate::compiler_investigate::clue() == *token
}

pub(crate) fn primary_spec(spec: &AbilitySpec) -> Option<AbilitySpec> {
    if spec.kind != AbilityKind::Spell {
        return None;
    }
    let Some(EffectSpec::CreateToken {
        count: crate::ResolutionNumberExpression::Constant(1),
        token,
    }) = spec.effects.last()
    else {
        return None;
    };
    is_clue(token).then_some(())?;
    let mut primary = spec.clone();
    primary.effects.pop();
    (supported_primary(&primary.effects)).then_some(primary)
}

pub(crate) fn lower(spec: &AbilitySpec) -> Option<Program> {
    let primary = primary_spec(spec)?;
    if let Some(program) = crate::compiler_food::lower_destroy_then_create(spec) {
        return Some(program);
    }
    let mut program = crate::compiler::lower_one_effect_spec(&primary)?;
    if program.kind != ProgramKind::Resolution
        || program
            .required_capabilities
            .contains(&Capability::PlayerDecision)
        || !matches!(program.operations.last(), Some(Operation::Return))
    {
        return None;
    }

    let mut next_index = crate::compiler::spell_cantrip::next_register_index(&program)?;
    let mut remaining_targets = spec
        .targets
        .iter()
        .map(|target| usize::from(target.maximum))
        .sum::<usize>();
    let controller = program
        .parameters
        .iter()
        .find(|parameter| {
            if matches!(parameter.value_type, ValueType::Player | ValueType::Target) {
                if remaining_targets == 0 {
                    return parameter.value_type == ValueType::Player;
                }
                remaining_targets -= 1;
            }
            false
        })
        .copied();
    let controller = if let Some(controller) = controller {
        controller
    } else {
        let controller = Register::new(next_index, ValueType::Player);
        next_index = next_index.checked_add(1)?;
        program.parameters.push(controller);
        controller
    };
    let definition = Register::new(next_index, ValueType::Definition);
    next_index = next_index.checked_add(1)?;
    program.parameters.push(definition);
    let one = Register::new(next_index, ValueType::Int);
    program.operations.pop();
    program.operations.extend([
        Operation::ConstInt { out: one, value: 1 },
        Operation::ProposeEvent {
            kind: ProposalKind::CreateToken,
            inputs: vec![definition, controller, one],
        },
        Operation::Return,
    ]);
    program
        .required_capabilities
        .insert(Capability::CreateTokenProposal);
    Some(program)
}

#[cfg(test)]
#[path = "compiler_investigate_rider_tests.rs"]
pub(crate) mod tests;

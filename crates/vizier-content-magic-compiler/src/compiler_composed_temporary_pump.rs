//! Adjacent temporary target pumps and Treasure creation resolve as one spell.

use crate::{
    AbilityAst, AbilityKind, AbilitySpec, EffectDuration, EffectRecipient, EffectSpec,
    ResolutionNumberExpression, SpellEffectSpec,
};
use vizier_rules::{Capability, Operation, Program, ProposalKind, Register, ValueType};

pub(super) fn pump_and_treasure(pump: AbilityAst, treasure: AbilityAst) -> Option<SpellEffectSpec> {
    let (AbilityAst::SpellEffects(mut pump), AbilityAst::SpellEffects(treasure)) = (pump, treasure)
    else {
        return None;
    };
    if !is_temporary_target_pump(&pump) || !is_treasure_creation(&treasure) {
        return None;
    }
    pump.effects.extend(treasure.effects);
    Some(pump)
}

fn is_temporary_target_pump(spell: &SpellEffectSpec) -> bool {
    spell.duration == Some(EffectDuration::UntilEndOfTurn)
        && spell.targets.len() == 1
        && matches!(
            spell.effects.as_slice(),
            [
                EffectSpec::Pump {
                    recipient: EffectRecipient::Target,
                    ..
                },
                EffectSpec::GrantKeyword {
                    recipient: EffectRecipient::Target,
                    ..
                }
            ]
        )
}

fn is_treasure_creation(spell: &SpellEffectSpec) -> bool {
    spell.targets.is_empty()
        && spell.duration.is_none()
        && matches!(
            spell.effects.as_slice(),
            [EffectSpec::CreateToken { token, .. }] if token.subtypes == ["Treasure"]
        )
}

pub(super) fn lower(spec: &AbilitySpec) -> Option<Program> {
    let pump_spec = primary_spec(spec)?;
    let EffectSpec::CreateToken {
        count: ResolutionNumberExpression::Constant(count),
        ..
    } = spec.effects.last()?
    else {
        return None;
    };
    let mut program =
        crate::compiler_continuous_effect::combined_pump_keyword_resolution(&pump_spec)?;
    if !matches!(program.operations.last(), Some(Operation::Return)) {
        return None;
    }
    let definition = Register::new(
        super::spell_cantrip::next_register_index(&program)?,
        ValueType::Definition,
    );
    let controller = Register::new(definition.index.checked_add(1)?, ValueType::Player);
    let count_register = Register::new(controller.index.checked_add(1)?, ValueType::Int);
    program.parameters.extend([definition, controller]);
    program.operations.pop();
    program.operations.extend([
        Operation::ConstInt {
            out: count_register,
            value: *count,
        },
        Operation::ProposeEvent {
            kind: ProposalKind::CreateToken,
            inputs: vec![definition, controller, count_register],
        },
        Operation::Return,
    ]);
    program
        .required_capabilities
        .insert(Capability::CreateTokenProposal);
    Some(program)
}

pub(super) fn primary_spec(spec: &AbilitySpec) -> Option<AbilitySpec> {
    let [
        EffectSpec::Pump {
            recipient: EffectRecipient::Target,
            ..
        },
        EffectSpec::GrantKeyword {
            recipient: EffectRecipient::Target,
            ..
        },
        EffectSpec::CreateToken {
            count: ResolutionNumberExpression::Constant(count),
            token,
        },
    ] = spec.effects.as_slice()
    else {
        return None;
    };
    if spec.kind != AbilityKind::Spell
        || spec.duration != Some(EffectDuration::UntilEndOfTurn)
        || spec.targets.len() != 1
        || spec.targets[0].maximum != 1
        || spec.mode_choice.is_some()
        || token.copy_target
        || token.subtypes != ["Treasure"]
        || !(1..=i64::from(vizier_rules::MAXIMUM_BOUNDED_ITEMS)).contains(count)
    {
        return None;
    }
    let mut primary = spec.clone();
    primary.effects.pop();
    Some(primary)
}

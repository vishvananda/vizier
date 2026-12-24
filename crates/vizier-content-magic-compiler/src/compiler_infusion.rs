//! Infusion is an ability word (CR 207.2c), decorating the ordinary life-gain guard.
use crate::{AbilitySpec, EffectCondition, EffectSpec};
use vizier_rules::{Capability, Operation, Program, QueryKind, Register, ValueType};

#[path = "compiler_infusion_spell.rs"]
pub(super) mod spell;

pub(super) fn lower_condition(
    condition: &EffectCondition,
    negated: bool,
) -> Option<crate::PermanentSetCondition> {
    use crate::PermanentSetQuantifier as Q;
    let quantifier = match condition {
        EffectCondition::SourceControllerGainedLifeThisTurn => {
            Q::SourceControllerGainedLifeThisTurn
        }
        EffectCondition::SourceControllerSpellsCastThisTurnAtLeast(qualifier, minimum)
            if *minimum > 0 =>
        {
            Q::SourceControllerSpellsCastThisTurnAtLeast(*qualifier, *minimum)
        }
        EffectCondition::SourceControllerCardsDrawnThisTurnAtLeast(minimum) if *minimum > 0 => {
            Q::SourceControllerCardsDrawnThisTurnAtLeast(*minimum)
        }
        _ => return None,
    };
    Some(crate::PermanentSetCondition {
        negated,
        quantifier,
        predicate: crate::PermanentSetPredicate::default(),
    })
}

pub(super) fn lower(spec: &AbilitySpec) -> Option<Program> {
    if let Some(program) = spell::lower(spec) {
        return Some(program);
    }
    if spec.kind == crate::AbilityKind::Static {
        return None;
    }
    let [
        EffectSpec::Conditional {
            condition: EffectCondition::SourceControllerGainedLifeThisTurn,
            effect,
            otherwise: None,
        },
    ] = spec.effects.as_slice()
    else {
        return None;
    };
    let mut ordinary = spec.clone();
    ordinary.effects = vec![effect.as_ref().clone()];
    let mut program = crate::compiler::lower_spec(&ordinary);
    if program.operations == [Operation::Return] {
        return None;
    }
    let next = crate::compiler::spell_cantrip::next_register_index(&program)?;
    let controller = if let Some(player) = program
        .parameters
        .iter()
        .find(|p| p.value_type == ValueType::Player)
    {
        *player
    } else {
        let player = Register::new(next, ValueType::Player);
        program.parameters.push(player);
        player
    };
    let holds = Register::new(next.checked_add(1)?, ValueType::Bool);
    program.operations.pop();
    let inner = std::mem::take(&mut program.operations);
    program.required_capabilities.insert(Capability::StateQuery);
    program.operations = vec![
        Operation::Query {
            out: holds,
            kind: QueryKind::PlayerGainedLifeThisTurn,
            inputs: vec![controller],
        },
        Operation::If {
            condition: holds,
            then_operations: inner,
            else_operations: Vec::new(),
        },
        Operation::Return,
    ];
    Some(program)
}

#[cfg(test)]
#[path = "compiler_infusion_tests.rs"]
pub(crate) mod tests;

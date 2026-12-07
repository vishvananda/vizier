//! Damage and a turn-limited replacement share the existing Magic death hook.
use crate::{
    AbilityAst, EffectDuration, EffectRecipient, EffectSpec, NumberExpr, NumberVariable,
    TargetSpecPredicate,
};
use std::collections::BTreeSet;
use vizier_rules::DurationKind;
use vizier_rules::{
    ActionKind, CONTINUATION_VERSION, Capability, IR_VERSION, Operation, Program, ProgramKind,
    ProposalKind, QueryKind, Register, ValueType,
};

pub(crate) fn spell(
    target: TargetSpecPredicate,
    amount: NumberExpr,
    prohibits_regeneration: bool,
) -> (AbilityAst, &'static str, &'static str) {
    let mut effects = vec![
        EffectSpec::CreateDyingCreatureExileReplacement {
            recipient: EffectRecipient::Target,
        },
        EffectSpec::Primitive(crate::EffectPrimitive::DealDamage {
            kind: (),
            amount,
            recipient: EffectRecipient::Target,
        }),
    ];
    if prohibits_regeneration {
        effects.push(EffectSpec::CantBeRegeneratedUntilEndOfTurn);
    }
    (
        crate::ability_spec::spell_effects(
            vec![crate::ability_spec::one(target)],
            effects,
            Some(EffectDuration::UntilEndOfTurn),
        ),
        "spell.ordered_effects",
        "effects.ordered",
    )
}

pub(super) fn lower(spec: &crate::AbilitySpec) -> Option<Program> {
    let [target_spec] = spec.targets.as_slice() else {
        return None;
    };
    if target_spec.minimum != 1 || target_spec.maximum != 1 || !target_spec.distinct {
        return None;
    }
    let [
        EffectSpec::CreateDyingCreatureExileReplacement {
            recipient: EffectRecipient::Target,
        },
        EffectSpec::Primitive(crate::EffectPrimitive::DealDamage {
            kind: (),
            amount,
            recipient: EffectRecipient::Target,
        }),
        rest @ ..,
    ] = spec.effects.as_slice()
    else {
        return None;
    };
    let prohibits_regeneration = match rest {
        [] => false,
        [EffectSpec::CantBeRegeneratedUntilEndOfTurn] => true,
        _ => return None,
    };
    (spec.duration == Some(EffectDuration::UntilEndOfTurn)).then_some(())?;
    let target = Register::new(0, ValueType::Target);
    let amount_register = Register::new(1, ValueType::Int);
    let duration = Register::new(2, ValueType::Duration);
    let ability = Register::new(3, ValueType::Ability);
    let mut parameters = vec![target];
    let mut operations = vec![Operation::ValidateTarget {
        target,
        target_spec: 1,
    }];
    match amount {
        NumberExpr::Constant(value) if *value >= 0 => operations.push(Operation::ConstInt {
            out: amount_register,
            value: *value,
        }),
        NumberExpr::Variable(NumberVariable::ChosenX) => parameters.push(amount_register),
        _ => return None,
    }
    operations.push(Operation::ConstDuration {
        out: duration,
        value: DurationKind::UntilEndOfTurn,
    });
    let mut required_capabilities = BTreeSet::from([
        Capability::TargetValidation,
        Capability::CoreAction(ActionKind::CreateDyingCreatureExileReplacement),
        Capability::DamageProposal,
    ]);
    let captures = if prohibits_regeneration {
        parameters.push(ability);
        required_capabilities.insert(Capability::StateQuery);
        required_capabilities.insert(Capability::CoreAction(ActionKind::CreateContinuousEffect));
        let types = Register::new(4, ValueType::Int);
        let colors = Register::new(5, ValueType::Int);
        let is_creature = Register::new(6, ValueType::Bool);
        operations.extend([
            Operation::ConstInt {
                out: types,
                value: i64::from(crate::PermanentType::Creature.runtime_bit()),
            },
            Operation::ConstInt {
                out: colors,
                value: 0,
            },
            Operation::Query {
                out: is_creature,
                kind: QueryKind::TargetMatchesCharacteristics,
                inputs: vec![target, types, colors],
            },
            Operation::If {
                condition: is_creature,
                then_operations: vec![
                    Operation::Capture {
                        capture_tag: crate::compiler_continuous_effect::TARGET_CAPTURE,
                        value: target,
                    },
                    Operation::ApplyAction {
                        kind: ActionKind::CreateContinuousEffect,
                        inputs: vec![ability, duration],
                        continuation_slot: None,
                        item_bound: 1,
                    },
                ],
                else_operations: Vec::new(),
            },
        ]);
        crate::compiler_continuous_captures::target_effect_captures()
    } else {
        Vec::new()
    };
    // Install before damage: state-based deaths must already see the replacement.
    operations.extend([
        Operation::ApplyAction {
            kind: ActionKind::CreateDyingCreatureExileReplacement,
            inputs: vec![target, duration],
            continuation_slot: None,
            item_bound: 1,
        },
        Operation::ProposeEvent {
            kind: ProposalKind::Damage,
            inputs: vec![target, amount_register],
        },
        Operation::Return,
    ]);
    Some(Program {
        version: IR_VERSION,
        continuation_version: CONTINUATION_VERSION,
        kind: ProgramKind::Resolution,
        parameters,
        captures,
        required_capabilities,
        operations,
    })
}

#[cfg(test)]
#[path = "compiler_damage_dying_exile_tests.rs"]
mod tests;

#[cfg(test)]
pub(super) fn assert_foundation() {
    tests::damage_death_rider_compiles_roundtrips_and_renders_generic_numbers();
}

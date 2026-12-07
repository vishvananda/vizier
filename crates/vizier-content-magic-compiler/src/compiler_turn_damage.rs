use std::collections::BTreeSet;

use vizier_rules::{
    CONTINUATION_VERSION, Capability, IR_VERSION, Operation, Program, ProgramKind, ProposalKind,
    QueryKind, Register, ValueType,
};

use crate::ability_spec::{one, spell_effects};
use crate::{AbilityAst, EffectSpec, PermanentType, TargetSpecPredicate};

pub(crate) fn gain_twice_artifact_damage() -> (AbilityAst, &'static str, &'static str) {
    (
        spell_effects(
            Vec::new(),
            vec![EffectSpec::GainLifeEqualToDamageByPermanentTypeThisTurn {
                permanent_type: PermanentType::Artifact,
                multiplier: 2,
            }],
            None,
        ),
        "life.gain_equal_to_filtered_damage_this_turn",
        "life.gain_filtered_damage_turn_total",
    )
}

pub(crate) fn gain_then_damage() -> (AbilityAst, &'static str, &'static str) {
    (
        spell_effects(
            vec![one(TargetSpecPredicate::SourceControllerPermanentTypes(
                vec![PermanentType::Creature],
            ))],
            vec![EffectSpec::GainLifeThenDamageControllerCreatureEqualToControllerDamageThisTurn],
            None,
        ),
        "life.gain_then_damage_controller_creature_equal_to_damage_this_turn",
        "damage.controller_turn_total",
    )
}

pub(super) fn lower_effect(effect: &EffectSpec) -> Option<Program> {
    match effect {
        EffectSpec::GainLifeThenDamageControllerCreatureEqualToControllerDamageThisTurn => {
            Some(turn_damage_transfer_program())
        }
        EffectSpec::GainLifeEqualToDamageByPermanentTypeThisTurn {
            permanent_type,
            multiplier,
        } => Some(filtered_turn_damage_life_program(
            *permanent_type,
            *multiplier,
        )),
        _ => None,
    }
}

fn filtered_turn_damage_life_program(permanent_type: PermanentType, multiplier: i64) -> Program {
    let controller = Register::new(0, ValueType::Player);
    let permanent_type_mask = Register::new(1, ValueType::Int);
    let damage = Register::new(2, ValueType::Int);
    let multiplier_register = Register::new(3, ValueType::Int);
    let amount = Register::new(4, ValueType::Int);
    Program {
        version: IR_VERSION,
        continuation_version: CONTINUATION_VERSION,
        kind: ProgramKind::Resolution,
        parameters: vec![controller],
        captures: Vec::new(),
        required_capabilities: BTreeSet::from([
            Capability::StateQuery,
            Capability::LifeChangeProposal,
        ]),
        operations: vec![
            Operation::ConstInt {
                out: permanent_type_mask,
                value: i64::from(permanent_type.runtime_bit()),
            },
            Operation::Query {
                out: damage,
                kind: QueryKind::PlayerDamageByPermanentTypeThisTurn,
                inputs: vec![controller, permanent_type_mask],
            },
            Operation::ConstInt {
                out: multiplier_register,
                value: multiplier,
            },
            Operation::CheckedMultiply {
                out: amount,
                left: damage,
                right: multiplier_register,
            },
            Operation::ProposeEvent {
                kind: ProposalKind::LifeChange,
                inputs: vec![controller, amount],
            },
            Operation::Return,
        ],
    }
}

fn turn_damage_transfer_program() -> Program {
    let target = Register::new(0, ValueType::Target);
    let controller = Register::new(1, ValueType::Player);
    let amount = Register::new(2, ValueType::Int);
    Program {
        version: IR_VERSION,
        continuation_version: CONTINUATION_VERSION,
        kind: ProgramKind::Resolution,
        parameters: vec![target, controller],
        captures: Vec::new(),
        required_capabilities: BTreeSet::from([
            Capability::TargetValidation,
            Capability::StateQuery,
            Capability::LifeChangeProposal,
            Capability::DamageProposal,
        ]),
        operations: vec![
            Operation::ValidateTarget {
                target,
                target_spec: 1,
            },
            Operation::Query {
                out: amount,
                kind: QueryKind::PlayerDamageThisTurn,
                inputs: vec![controller],
            },
            Operation::ProposeEvent {
                kind: ProposalKind::LifeChange,
                inputs: vec![controller, amount],
            },
            Operation::ProposeEvent {
                kind: ProposalKind::Damage,
                inputs: vec![target, amount],
            },
            Operation::Return,
        ],
    }
}

#[cfg(test)]
mod tests {
    use vizier_rules::{Operation, ProposalKind, QueryKind};

    use crate::{AbilityAst, EffectSpec, default_ruleset};

    #[test]
    fn turn_damage_transfer_compiles_without_card_identity() {
        let ruleset = default_ruleset().expect("ruleset");
        let source = r#"{"oracle_id":"00000000-0000-4000-8000-000000000182","name":"Any Reflection","layout":"normal","mana_cost":"{1}{B}","type_line":"Instant","oracle_text":"You gain life equal to the damage dealt to you this turn. Any Reflection deals damage to target creature you control equal to the damage dealt to you this turn.","colors":["B"]}"#;
        let compiled =
            crate::compile_oracle_fixture(source, &ruleset).expect("turn damage transfer");

        assert!(matches!(
            compiled.abilities[0].ast,
            AbilityAst::SpellEffects(ref spec)
                if matches!(
                    spec.effects.as_slice(),
                    [EffectSpec::GainLifeThenDamageControllerCreatureEqualToControllerDamageThisTurn]
                )
        ));
        assert!(matches!(
            compiled.abilities[0].program.operations.as_slice(),
            [
                Operation::ValidateTarget { .. },
                Operation::Query {
                    kind: QueryKind::PlayerDamageThisTurn,
                    ..
                },
                Operation::ProposeEvent {
                    kind: ProposalKind::LifeChange,
                    ..
                },
                Operation::ProposeEvent {
                    kind: ProposalKind::Damage,
                    ..
                },
                Operation::Return,
            ]
        ));
        assert!(
            !compiled.abilities[0]
                .program
                .operations
                .iter()
                .any(|operation| matches!(operation, Operation::NativeCall { .. }))
        );
    }

    #[test]
    fn filtered_turn_damage_life_gain_compiles_without_card_identity() {
        let ruleset = default_ruleset().expect("ruleset");
        let source = r#"{"oracle_id":"00000000-0000-4000-8000-000000000183","name":"Any Polarity","layout":"normal","mana_cost":"{W}{W}","type_line":"Instant","oracle_text":"You gain X life, where X is twice the damage dealt to you so far this turn by artifacts.","colors":["W"]}"#;
        let compiled = crate::compile_oracle_fixture(source, &ruleset)
            .expect("filtered turn damage life gain");

        assert!(matches!(
            compiled.abilities[0].ast,
            AbilityAst::SpellEffects(ref spec)
                if matches!(
                    spec.effects.as_slice(),
                    [EffectSpec::GainLifeEqualToDamageByPermanentTypeThisTurn {
                        permanent_type: crate::PermanentType::Artifact,
                        multiplier: 2,
                    }]
                )
        ));
        assert!(matches!(
            compiled.abilities[0].program.operations.as_slice(),
            [
                Operation::ConstInt { .. },
                Operation::Query {
                    kind: QueryKind::PlayerDamageByPermanentTypeThisTurn,
                    ..
                },
                Operation::ConstInt { value: 2, .. },
                Operation::CheckedMultiply { .. },
                Operation::ProposeEvent {
                    kind: ProposalKind::LifeChange,
                    ..
                },
                Operation::Return,
            ]
        ));
        assert!(
            !compiled.abilities[0]
                .program
                .operations
                .iter()
                .any(|operation| matches!(operation, Operation::NativeCall { .. }))
        );
    }
}

use std::collections::BTreeSet;

use vizier_content_magic::PermanentType;
use vizier_core::PlayerId;
use vizier_rules::{
    CONTINUATION_VERSION, Capability, IR_VERSION, Operation, Program, ProgramKind, QueryKind,
    Register, RulesetBuilder, ValueType,
};

use super::tests::{FixedStateQueries, life_change};
use super::{EvaluationError, ProgramEffect, RuntimeValue, evaluate};

#[test]
fn filtered_turn_damage_query_and_checked_multiply_emit_life_change() {
    let player = Register::new(0, ValueType::Player);
    let permanent_type = Register::new(1, ValueType::Int);
    let damage = Register::new(2, ValueType::Int);
    let multiplier = Register::new(3, ValueType::Int);
    let amount = Register::new(4, ValueType::Int);
    let mut program = Program {
        version: IR_VERSION,
        continuation_version: CONTINUATION_VERSION,
        kind: ProgramKind::Resolution,
        parameters: vec![player],
        captures: Vec::new(),
        required_capabilities: BTreeSet::from([
            Capability::StateQuery,
            Capability::LifeChangeProposal,
        ]),
        operations: vec![
            Operation::ConstInt {
                out: permanent_type,
                value: i64::from(PermanentType::Artifact.runtime_bit()),
            },
            Operation::Query {
                out: damage,
                kind: QueryKind::PlayerDamageByPermanentTypeThisTurn,
                inputs: vec![player, permanent_type],
            },
            Operation::ConstInt {
                out: multiplier,
                value: 2,
            },
            Operation::CheckedMultiply {
                out: amount,
                left: damage,
                right: multiplier,
            },
            life_change(player, amount),
            Operation::Return,
        ],
    };
    let mut builder = RulesetBuilder::default();
    for capability in &program.required_capabilities {
        builder.provide_capability(*capability);
    }
    let ruleset = builder.freeze().expect("ruleset");

    assert_eq!(
        evaluate(
            &FixedStateQueries,
            &ruleset,
            &program,
            vec![RuntimeValue::Player(PlayerId(3))],
        ),
        Ok(vec![ProgramEffect::LifeChange {
            player: PlayerId(3),
            amount: 16,
        }])
    );

    let invalid_mask =
        i64::from(PermanentType::Artifact.runtime_bit() | PermanentType::Creature.runtime_bit());
    let Operation::ConstInt { value, .. } = &mut program.operations[0] else {
        unreachable!()
    };
    *value = invalid_mask;
    assert_eq!(
        evaluate(
            &FixedStateQueries,
            &ruleset,
            &program,
            vec![RuntimeValue::Player(PlayerId(3))],
        ),
        Err(EvaluationError::InvalidPermanentTypeMask(invalid_mask))
    );
}

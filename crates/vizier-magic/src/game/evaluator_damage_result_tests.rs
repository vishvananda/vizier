use std::collections::BTreeSet;

use vizier_core::PlayerId;
use vizier_rules::{
    ActionKind, CONTINUATION_VERSION, Capability, IR_VERSION, Operation, Program, ProgramKind,
    ProposalKind, Register, RulesetBuilder, ValueType,
};

use super::{ProgramEffect, RuntimeValue, evaluate, tests::NoQueries};
use crate::state::TargetRef;

#[test]
fn damage_result_sequence_emits_linked_runtime_effects() {
    let target = Register::new(0, ValueType::Target);
    let amount = Register::new(1, ValueType::Int);
    let player = Register::new(2, ValueType::Player);
    let result = Register::new(3, ValueType::DamageResult);
    let program = Program {
        version: IR_VERSION,
        continuation_version: CONTINUATION_VERSION,
        kind: ProgramKind::Resolution,
        parameters: vec![target, amount, player],
        captures: Vec::new(),
        required_capabilities: BTreeSet::from([
            Capability::DamageProposal,
            Capability::CoreAction(ActionKind::GainLifeEqualToDamageDealtBoundedByRecipient),
        ]),
        operations: vec![
            Operation::ProposeEventWithResult {
                out: result,
                kind: ProposalKind::Damage,
                inputs: vec![target, amount],
            },
            Operation::ApplyAction {
                kind: ActionKind::GainLifeEqualToDamageDealtBoundedByRecipient,
                inputs: vec![player, result, target],
                continuation_slot: None,
                item_bound: 1,
            },
            Operation::Return,
        ],
    };
    let mut ruleset = RulesetBuilder::default();
    ruleset.provide_capability(Capability::DamageProposal);
    ruleset.provide_capability(Capability::CoreAction(
        ActionKind::GainLifeEqualToDamageDealtBoundedByRecipient,
    ));
    let ruleset = ruleset.freeze().expect("ruleset");
    let player = PlayerId(1);
    let target = TargetRef::Player(PlayerId(2));

    assert_eq!(
        evaluate(
            &NoQueries,
            &ruleset,
            &program,
            vec![
                RuntimeValue::Target(target.clone()),
                RuntimeValue::Int(4),
                RuntimeValue::Player(player),
            ],
        ),
        Ok(vec![
            ProgramEffect::DamageWithResult {
                target: target.clone(),
                amount: 4,
                result: 3,
            },
            ProgramEffect::GainLifeEqualToDamageDealtBoundedByRecipient {
                player,
                result: 3,
                target,
            },
        ])
    );
}

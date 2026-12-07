use crate::state::EvaluatedProposal;
use std::collections::BTreeSet;

use vizier_content_magic::PermanentType;
use vizier_core::{ObjectId, PlayerId};
use vizier_rules::{
    ActionKind, CONTINUATION_VERSION, Capability, IR_VERSION, IntegerComparison, Operation,
    Program, ProgramKind, QueryKind, Register, RulesetBuilder, ValueType,
};

use super::{ProgramEffect, RuntimeValue, evaluate, tests::NoQueries};
use crate::state::{ObjectLocation, RegionId, TargetRef};

#[test]
fn condition_query_and_optional_move_evaluate_without_native_dispatch() {
    let source = Register::new(0, ValueType::Target);
    let mask = Register::new(1, ValueType::Int);
    let count = Register::new(2, ValueType::Int);
    let minimum = Register::new(3, ValueType::Int);
    let holds = Register::new(4, ValueType::Bool);
    let condition = Program {
        version: IR_VERSION,
        continuation_version: CONTINUATION_VERSION,
        kind: ProgramKind::TriggerCondition,
        parameters: vec![source],
        captures: Vec::new(),
        required_capabilities: BTreeSet::from([Capability::StateQuery]),
        operations: vec![
            Operation::ConstInt {
                out: mask,
                value: i64::from(PermanentType::Creature.runtime_bit()),
            },
            Operation::Query {
                out: count,
                kind: QueryKind::ObjectsAboveSourceByCardTypeCount,
                inputs: vec![source, mask],
            },
            Operation::ConstInt {
                out: minimum,
                value: 3,
            },
            Operation::CompareInt {
                out: holds,
                left: count,
                right: minimum,
                comparison: IntegerComparison::GreaterThanOrEqual,
            },
            Operation::If {
                condition: holds,
                then_operations: vec![Operation::Return],
                else_operations: vec![Operation::Fail { code: 1 }],
            },
        ],
    };
    let mut builder = RulesetBuilder::default();
    builder.provide_capability(Capability::StateQuery);
    let ruleset = builder.freeze().expect("condition ruleset");
    let object = ObjectId::from_parts(7, 1);
    assert_eq!(
        evaluate(
            &NoQueries,
            &ruleset,
            &condition,
            vec![RuntimeValue::Target(TargetRef::Object(object))],
        ),
        Ok(Vec::new())
    );

    let player = Register::new(0, ValueType::Player);
    let target = Register::new(1, ValueType::Target);
    let destination = Register::new(2, ValueType::Region);
    let move_program = Program {
        version: IR_VERSION,
        continuation_version: CONTINUATION_VERSION,
        kind: ProgramKind::TriggerResolution,
        parameters: vec![player, target, destination],
        captures: Vec::new(),
        required_capabilities: BTreeSet::from([
            Capability::PlayerDecision,
            Capability::CoreAction(ActionKind::MayMoveObject),
        ]),
        operations: vec![
            Operation::ApplyAction {
                kind: ActionKind::MayMoveObject,
                inputs: vec![player, target, destination, player],
                continuation_slot: Some(0),
                item_bound: 1,
            },
            Operation::Return,
        ],
    };
    let mut builder = RulesetBuilder::default();
    for capability in &move_program.required_capabilities {
        builder.provide_capability(*capability);
    }
    let ruleset = builder.freeze().expect("move ruleset");
    let player = PlayerId(2);
    let destination = ObjectLocation {
        region: RegionId::from_index(3),
        container: None,
    };
    assert_eq!(
        evaluate(
            &NoQueries,
            &ruleset,
            &move_program,
            vec![
                RuntimeValue::Player(player),
                RuntimeValue::Target(TargetRef::Object(object)),
                RuntimeValue::Region(destination),
            ],
        ),
        Ok(vec![ProgramEffect::Proposal(EvaluatedProposal::ZoneMove(
            crate::state::EvaluatedZoneMove::ordinary(
                TargetRef::Object(object),
                destination,
                player
            ),
        ))])
    );
}

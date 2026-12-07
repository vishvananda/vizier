use std::collections::BTreeSet;

use vizier_core::{ObjectId, PlayerId};
use vizier_rules::{
    ActionKind, CONTINUATION_VERSION, Capability, IR_VERSION, Operation, Program, ProgramKind,
    QueryKind, Register, RulesetBuilder, SelectorKind, ValueType,
};

use super::tests::NoQueries;
use super::{ProgramEffect, RuntimeValue, evaluate};
use crate::state::{ObjectLocation, ObjectReference, RegionId};

#[test]
fn optional_destruction_is_emitted_only_while_source_is_in_region() {
    let player_register = Register::new(0, ValueType::Player);
    let source_register = Register::new(1, ValueType::Object);
    let battlefield_register = Register::new(2, ValueType::Region);
    let source_is_present = Register::new(3, ValueType::Bool);
    let candidates = Register::new(4, ValueType::ObjectSet);
    let regeneration_allowed = Register::new(5, ValueType::Bool);
    let optional = Register::new(6, ValueType::Bool);
    let program = Program {
        version: IR_VERSION,
        continuation_version: CONTINUATION_VERSION,
        kind: ProgramKind::Resolution,
        parameters: vec![player_register, source_register, battlefield_register],
        captures: Vec::new(),
        required_capabilities: BTreeSet::from([
            Capability::StateQuery,
            Capability::CandidateSelection,
            Capability::PlayerDecision,
            Capability::CoreAction(ActionKind::ChooseAndDestroyOneObject),
        ]),
        operations: vec![
            Operation::Query {
                out: source_is_present,
                kind: QueryKind::ObjectInRegion,
                inputs: vec![source_register, battlefield_register],
            },
            Operation::Select {
                out: candidates,
                selector: SelectorKind::ObjectsInRegion,
                inputs: vec![battlefield_register],
                maximum: 32,
            },
            Operation::ConstBool {
                out: regeneration_allowed,
                value: true,
            },
            Operation::ConstBool {
                out: optional,
                value: true,
            },
            Operation::If {
                condition: source_is_present,
                then_operations: vec![Operation::ApplyAction {
                    kind: ActionKind::ChooseAndDestroyOneObject,
                    inputs: vec![player_register, candidates, regeneration_allowed, optional],
                    continuation_slot: Some(0),
                    item_bound: 32,
                }],
                else_operations: Vec::new(),
            },
            Operation::Return,
        ],
    };
    let mut builder = RulesetBuilder::default();
    for capability in &program.required_capabilities {
        builder.provide_capability(*capability);
    }
    let ruleset = builder.freeze().expect("optional-destruction ruleset");
    let player = PlayerId(3);
    let source = ObjectReference::Live(ObjectId::from_parts(31, 1));
    let other = ObjectReference::Live(ObjectId::from_parts(32, 1));
    let battlefield = ObjectLocation {
        region: RegionId::from_index(7),
        container: None,
    };

    assert_eq!(
        evaluate(
            &NoQueries,
            &ruleset,
            &program,
            vec![
                RuntimeValue::Player(player),
                RuntimeValue::Object(source.clone()),
                RuntimeValue::Region(battlefield),
            ],
        ),
        Ok(vec![ProgramEffect::ChooseAndDestroyOneObject {
            player,
            candidates: vec![source, other],
            regeneration_allowed: true,
            optional: true,
        }])
    );
    assert_eq!(
        evaluate(
            &NoQueries,
            &ruleset,
            &program,
            vec![
                RuntimeValue::Player(player),
                RuntimeValue::Object(ObjectReference::Live(ObjectId::from_parts(33, 1))),
                RuntimeValue::Region(battlefield),
            ],
        ),
        Ok(Vec::new())
    );
}

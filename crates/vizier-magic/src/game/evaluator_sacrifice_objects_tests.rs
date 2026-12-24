use std::collections::BTreeSet;

use vizier_core::{ObjectId, PlayerId};
use vizier_rules::{
    ActionKind, CONTINUATION_VERSION, Capability, IR_VERSION, Operation, Program, ProgramKind,
    Register, RulesetBuilder, SelectorKind, ValueType,
};

use super::tests::NoQueries;
use super::{CoreActionEffect, ProgramEffect, RuntimeValue, evaluate};
use crate::state::ObjectReference;

#[test]
fn filtered_selection_preserves_candidates() {
    let player = Register::new(0, ValueType::Player);
    let candidates = Register::new(1, ValueType::ObjectSet);
    let count = Register::new(2, ValueType::Int);
    let nontokens = Register::new(3, ValueType::ObjectSet);
    let program = Program {
        version: IR_VERSION,
        continuation_version: CONTINUATION_VERSION,
        kind: ProgramKind::TriggerResolution,
        parameters: vec![player, candidates, count],
        captures: Vec::new(),
        required_capabilities: BTreeSet::from([
            Capability::CandidateSelection,
            Capability::PlayerDecision,
            Capability::CoreAction(ActionKind::ObjectSelection),
        ]),
        operations: vec![
            Operation::Select {
                out: nontokens,
                selector: SelectorKind::ObjectsInSetWithoutTokens,
                inputs: vec![candidates],
                maximum: 8,
            },
            Operation::ApplyAction {
                kind: ActionKind::ObjectSelection,
                inputs: vec![player, nontokens, count],
                continuation_slot: Some(0),
                item_bound: 8,
            },
            Operation::Return,
        ],
    };
    let mut builder = RulesetBuilder::default();
    for capability in &program.required_capabilities {
        builder.provide_capability(*capability);
    }
    let ruleset = builder.freeze().expect("filtered selection ruleset");
    let player = PlayerId(3);
    let card = ObjectReference::Live(ObjectId::from_parts(31, 1));
    let token = ObjectReference::Live(ObjectId::from_parts(32, 1));

    assert_eq!(
        evaluate(
            &NoQueries,
            &ruleset,
            &program,
            vec![
                RuntimeValue::Player(player),
                RuntimeValue::ObjectSet(vec![card.clone(), token]),
                RuntimeValue::Int(2),
            ],
        ),
        Ok(vec![ProgramEffect::CoreAction(
            CoreActionEffect::ObjectSelection {
                player,
                objects: vec![card],
                count: 2,
                library_owner: None,
                by_chance: false,
                test: None,
                search: false,
                policy: vizier_rules::LibrarySelectionPolicy {
                    require_count: true,
                    ordered: false
                },
            }
        )])
    );
}

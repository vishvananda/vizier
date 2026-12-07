use std::collections::BTreeSet;

use vizier_core::PlayerId;
use vizier_rules::{
    ActionKind, CONTINUATION_VERSION, Capability, IR_VERSION, Operation, Program, ProgramKind,
    Register, RulesetBuilder, SelectorKind, ValueType,
};

use super::tests::OrderedPlayers;
use super::{ProgramEffect, evaluate};

#[test]
fn resource_equalization_preserves_player_order_and_bound() {
    let players = Register::new(0, ValueType::PlayerSet);
    let program = Program {
        version: IR_VERSION,
        continuation_version: CONTINUATION_VERSION,
        kind: ProgramKind::Resolution,
        parameters: Vec::new(),
        captures: Vec::new(),
        required_capabilities: BTreeSet::from([
            Capability::CandidateSelection,
            Capability::PlayerDecision,
            Capability::RegionQuery,
            Capability::StateQuery,
            Capability::CoreAction(ActionKind::EqualizeLandHandCreatureCounts),
        ]),
        operations: vec![
            Operation::Select {
                out: players,
                selector: SelectorKind::PlayersInTurnOrder,
                inputs: Vec::new(),
                maximum: 4,
            },
            Operation::ApplyAction {
                kind: ActionKind::EqualizeLandHandCreatureCounts,
                inputs: vec![players],
                continuation_slot: Some(0),
                item_bound: 4,
            },
            Operation::Return,
        ],
    };
    let mut builder = RulesetBuilder::default();
    for capability in &program.required_capabilities {
        builder.provide_capability(*capability);
    }
    let ruleset = builder.freeze().expect("resource equalization ruleset");
    let players = vec![PlayerId(2), PlayerId(3), PlayerId(1)];

    assert_eq!(
        evaluate(
            &OrderedPlayers(players.clone()),
            &ruleset,
            &program,
            Vec::new(),
        ),
        Ok(vec![ProgramEffect::EqualizeLandHandCreatureCounts {
            players,
            maximum: 4,
        }])
    );
}

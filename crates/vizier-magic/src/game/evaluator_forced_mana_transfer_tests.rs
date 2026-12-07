use std::collections::BTreeSet;

use vizier_core::PlayerId;
use vizier_rules::{
    ActionKind, CONTINUATION_VERSION, Capability, IR_VERSION, Operation, Program, ProgramKind,
    Register, RulesetBuilder, ValueType,
};

use super::tests::NoQueries;
use super::{ProgramEffect, RuntimeValue, evaluate};
use crate::state::TargetRef;

#[test]
fn forced_land_mana_transfer_preserves_target_and_bound() {
    let target = Register::new(0, ValueType::Target);
    let program = Program {
        version: IR_VERSION,
        continuation_version: CONTINUATION_VERSION,
        kind: ProgramKind::Resolution,
        parameters: vec![target],
        captures: Vec::new(),
        required_capabilities: BTreeSet::from([
            Capability::CandidateSelection,
            Capability::PlayerDecision,
            Capability::CoreAction(ActionKind::ForceLandManaAbilitiesAndTransferPool),
        ]),
        operations: vec![
            Operation::ApplyAction {
                kind: ActionKind::ForceLandManaAbilitiesAndTransferPool,
                inputs: vec![target],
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
    let ruleset = builder.freeze().expect("forced mana transfer ruleset");
    let target = TargetRef::Player(PlayerId(2));

    assert_eq!(
        evaluate(
            &NoQueries,
            &ruleset,
            &program,
            vec![RuntimeValue::Target(target.clone())],
        ),
        Ok(vec![ProgramEffect::ForcedLandManaTransfer {
            target,
            maximum: 8,
        }])
    );
}

//! The counter-bearing face-up action must survive typed evaluation.
use std::collections::BTreeSet;

use vizier_core::ObjectId;
use vizier_rules::{
    ActionKind, CONTINUATION_VERSION, Capability, IR_VERSION, Operation, Program, ProgramKind,
    Register, RulesetBuilder, ValueType,
};

use super::tests::NoQueries;
use super::{CoreActionEffect, ProgramEffect, RuntimeValue, evaluate};
use crate::state::TargetRef;

pub(super) fn face_up_actions_preserve_counter_distinction() {
    let target = TargetRef::Object(ObjectId::from_parts(7, 1));
    for (kind, plus_one_counter) in [
        (ActionKind::TurnSourceFaceUp, false),
        (ActionKind::TurnSourceFaceUpWithPlusOneCounter, true),
    ] {
        let register = Register::new(0, ValueType::Target);
        let program = Program {
            version: IR_VERSION,
            continuation_version: CONTINUATION_VERSION,
            kind: ProgramKind::Resolution,
            parameters: vec![register],
            captures: Vec::new(),
            required_capabilities: BTreeSet::from([Capability::CoreAction(kind)]),
            operations: vec![
                Operation::ApplyAction {
                    kind,
                    inputs: vec![register],
                    continuation_slot: None,
                    item_bound: 1,
                },
                Operation::Return,
            ],
        };
        let mut ruleset = RulesetBuilder::default();
        ruleset.provide_capability(Capability::CoreAction(kind));
        let ruleset = ruleset.freeze().expect("ruleset");
        assert_eq!(
            evaluate(
                &NoQueries,
                &ruleset,
                &program,
                vec![RuntimeValue::Target(target.clone())]
            ),
            Ok(vec![ProgramEffect::CoreAction(
                CoreActionEffect::TurnSourceFaceUp {
                    target: target.clone(),
                    plus_one_counter,
                }
            )])
        );
    }
}

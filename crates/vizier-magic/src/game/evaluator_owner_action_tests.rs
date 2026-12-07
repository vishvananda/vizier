use std::collections::BTreeSet;

use vizier_core::{ObjectId, PlayerId};
use vizier_rules::{
    ActionKind, CONTINUATION_VERSION, Capability, IR_VERSION, Operation, Program, ProgramKind,
    Register, RulesetBuilder, ValueType,
};

use super::{CoreActionEffect, ProgramEffect, RuntimeValue, evaluate, tests::NoQueries};
use crate::state::TargetRef;

#[test]
fn object_owner_change_preserves_target_and_new_owner() {
    let target = Register::new(0, ValueType::Target);
    let owner = Register::new(1, ValueType::Player);
    let program = Program {
        version: IR_VERSION,
        continuation_version: CONTINUATION_VERSION,
        kind: ProgramKind::Resolution,
        parameters: vec![target, owner],
        captures: Vec::new(),
        required_capabilities: BTreeSet::from([Capability::CoreAction(
            ActionKind::ChangeObjectOwner,
        )]),
        operations: vec![
            Operation::ApplyAction {
                kind: ActionKind::ChangeObjectOwner,
                inputs: vec![target, owner],
                continuation_slot: None,
                item_bound: 1,
            },
            Operation::Return,
        ],
    };
    let mut builder = RulesetBuilder::default();
    builder.provide_capability(Capability::CoreAction(ActionKind::ChangeObjectOwner));
    let ruleset = builder.freeze().expect("object-owner change ruleset");
    let target = TargetRef::Object(ObjectId::from_parts(17, 1));
    let owner = PlayerId(3);

    assert_eq!(
        evaluate(
            &NoQueries,
            &ruleset,
            &program,
            vec![
                RuntimeValue::Target(target.clone()),
                RuntimeValue::Player(owner),
            ],
        ),
        Ok(vec![ProgramEffect::CoreAction(
            CoreActionEffect::ChangeObjectOwner { target, owner }
        )])
    );
}

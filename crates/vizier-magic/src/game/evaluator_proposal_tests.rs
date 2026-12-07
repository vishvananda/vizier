use std::collections::BTreeSet;

use vizier_core::ObjectId;
use vizier_rules::{
    CONTINUATION_VERSION, Capability, IR_VERSION, Operation, Program, ProgramKind, ProposalKind,
    Register, RulesetBuilder, ValueType,
};

use super::{CoreActionEffect, ProgramEffect, RuntimeValue, evaluate};
use crate::state::{ObjectReference, TargetRef};

use super::tests::NoQueries;

#[test]
fn discard_and_tap_state_proposals_lower_to_canonical_engine_effects() {
    let mut ruleset = RulesetBuilder::default();
    ruleset.provide_capability(Capability::DiscardProposal);
    ruleset.provide_capability(Capability::TapStateProposal);
    let ruleset = ruleset.freeze().expect("ruleset");
    let object = Register::new(0, ValueType::Object);
    let discard = Program {
        version: IR_VERSION,
        continuation_version: CONTINUATION_VERSION,
        kind: ProgramKind::Resolution,
        parameters: vec![object],
        captures: Vec::new(),
        required_capabilities: BTreeSet::from([Capability::DiscardProposal]),
        operations: vec![
            Operation::ProposeEvent {
                kind: ProposalKind::Discard,
                inputs: vec![object],
            },
            Operation::Return,
        ],
    };
    assert_eq!(
        evaluate(
            &NoQueries,
            &ruleset,
            &discard,
            vec![RuntimeValue::Object(ObjectReference::Live(
                ObjectId::from_parts(6, 1),
            ))],
        ),
        Ok(vec![ProgramEffect::CoreAction(
            CoreActionEffect::DiscardObject {
                object: ObjectReference::Live(ObjectId::from_parts(6, 1)),
            },
        )])
    );

    let target = Register::new(0, ValueType::Target);
    let tapped = Register::new(1, ValueType::Bool);
    let tap_state = Program {
        version: IR_VERSION,
        continuation_version: CONTINUATION_VERSION,
        kind: ProgramKind::Resolution,
        parameters: vec![target],
        captures: Vec::new(),
        required_capabilities: BTreeSet::from([Capability::TapStateProposal]),
        operations: vec![
            Operation::ConstBool {
                out: tapped,
                value: true,
            },
            Operation::ProposeEvent {
                kind: ProposalKind::TapState,
                inputs: vec![target, tapped],
            },
            Operation::Return,
        ],
    };
    let object = ObjectId::from_parts(7, 1);
    assert_eq!(
        evaluate(
            &NoQueries,
            &ruleset,
            &tap_state,
            vec![RuntimeValue::Target(TargetRef::Object(object))],
        ),
        Ok(vec![ProgramEffect::CoreAction(
            CoreActionEffect::SetObjectTapped {
                target: TargetRef::Object(object),
                tapped: true,
            },
        )])
    );
}

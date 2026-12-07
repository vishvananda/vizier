use std::collections::BTreeSet;

use crate::{
    ActionKind, ActionSuspension, ActionVisibility, CONTINUATION_VERSION, Capability, IR_VERSION,
    NativeRegistry, Operation, Program, ProgramKind, QueryKind, Register, SelectorKind, ValueType,
    verify,
};

#[test]
fn region_gated_optional_destruction_verifies() {
    let program = optional_destruction_program();

    verify(&program, &NativeRegistry::default()).expect("typed optional destruction");
    let contract = ActionKind::ChooseAndDestroyOneObject.contract();
    assert_eq!(
        contract.inputs,
        &[
            ValueType::Player,
            ValueType::ObjectSet,
            ValueType::Bool,
            ValueType::Bool
        ]
    );
    assert_eq!(contract.visibility, ActionVisibility::Public);
    assert_eq!(contract.suspension, ActionSuspension::TypedContinuation);
    assert_eq!(
        ActionKind::from_tag(52),
        Some(ActionKind::ChooseAndDestroyOneObject)
    );
}

pub(crate) fn optional_destruction_program() -> Program {
    let player = Register::new(0, ValueType::Player);
    let source = Register::new(1, ValueType::Object);
    let battlefield = Register::new(2, ValueType::Region);
    let source_is_present = Register::new(3, ValueType::Bool);
    let candidates = Register::new(4, ValueType::ObjectSet);
    let regeneration_allowed = Register::new(5, ValueType::Bool);
    let optional = Register::new(6, ValueType::Bool);
    Program {
        version: IR_VERSION,
        continuation_version: CONTINUATION_VERSION,
        kind: ProgramKind::Resolution,
        parameters: vec![player, source, battlefield],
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
                inputs: vec![source, battlefield],
            },
            Operation::Select {
                out: candidates,
                selector: SelectorKind::ObjectsInRegion,
                inputs: vec![battlefield],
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
                    inputs: vec![player, candidates, regeneration_allowed, optional],
                    continuation_slot: Some(0),
                    item_bound: 32,
                }],
                else_operations: Vec::new(),
            },
            Operation::Return,
        ],
    }
}

use super::*;
use crate::{
    CONTINUATION_VERSION, Capability, IR_VERSION, NativeRegistry, ProgramKind, Register, ValueType,
    verify,
};

fn integer(index: u16) -> Register {
    Register::new(index, ValueType::Int)
}

fn action(mode: Register, slot: u16) -> Operation {
    Operation::ApplyAction {
        kind: ActionKind::RandomHandProcedure,
        inputs: vec![Register::new(0, ValueType::Player), mode],
        continuation_slot: Some(slot),
        item_bound: 8,
    }
}

fn inspect(mut parameters: Vec<Register>, mut operations: Vec<Operation>) -> ProgramInvocations {
    parameters.insert(0, Register::new(0, ValueType::Player));
    operations.push(Operation::Return);
    let program = Program {
        version: IR_VERSION,
        continuation_version: CONTINUATION_VERSION,
        kind: ProgramKind::Resolution,
        parameters,
        captures: vec![],
        required_capabilities: [
            Capability::CandidateSelection,
            Capability::PlayerDecision,
            Capability::DiscardProposal,
            Capability::LifeChangeProposal,
            Capability::RevealProposal,
            Capability::CoreAction(ActionKind::RandomHandProcedure),
        ]
        .into(),
        operations,
    };
    verify(&program, &NativeRegistry::default()).expect("verified invocation fixture");
    inspect_invocations(&program)
}

#[test]
fn direct_constants_inherit_without_leaking_between_scopes() {
    let parent = integer(1);
    let local = integer(2);
    let result = inspect(
        vec![Register::new(3, ValueType::Bool)],
        vec![
            Operation::ConstInt {
                out: parent,
                value: 3,
            },
            Operation::If {
                condition: Register::new(3, ValueType::Bool),
                then_operations: vec![
                    Operation::ConstInt {
                        out: local,
                        value: 2,
                    },
                    action(local, 0),
                ],
                else_operations: vec![
                    Operation::ConstInt {
                        out: local,
                        value: 1,
                    },
                    action(local, 1),
                ],
            },
            action(parent, 2),
        ],
    );
    assert_eq!(
        result
            .actions
            .iter()
            .map(|action| action.integer_inputs.clone())
            .collect::<Vec<_>>(),
        vec![
            vec![None, Some(2)],
            vec![None, Some(1)],
            vec![None, Some(3)]
        ]
    );
    assert!(!result.chooses);
    assert!(!result.actions_are_isolated);
}

#[test]
fn computed_operands_stay_unknown_and_nested_choices_are_reported() {
    let known = integer(1);
    let computed = integer(2);
    let result = inspect(
        vec![
            Register::new(3, ValueType::PlayerSet),
            Register::new(6, ValueType::DecisionOptionSet),
        ],
        vec![
            Operation::ConstInt {
                out: known,
                value: 1,
            },
            Operation::CheckedAdd {
                out: computed,
                left: known,
                right: known,
            },
            action(computed, 0),
            Operation::ForEach {
                collection: Register::new(3, ValueType::PlayerSet),
                item: Register::new(4, ValueType::Player),
                maximum: 2,
                authority: crate::IterationAuthority::FiniteCollection,
                operations: vec![Operation::Choose {
                    out: Register::new(5, ValueType::Color),
                    player: Register::new(4, ValueType::Player),
                    options: Register::new(6, ValueType::DecisionOptionSet),
                    kind: crate::DecisionKind::Color,
                    continuation_slot: 1,
                    maximum: 1,
                }],
            },
        ],
    );
    assert_eq!(result.actions[0].integer_inputs, vec![None, None]);
    assert!(result.chooses);
    assert!(!result.actions_are_isolated);
}

#[test]
fn mutually_exclusive_action_sites_are_isolated() {
    let mode = integer(1);
    let condition = Register::new(3, ValueType::Bool);
    let result = inspect(
        vec![condition],
        vec![
            Operation::ConstInt {
                out: mode,
                value: 1,
            },
            Operation::If {
                condition,
                then_operations: vec![action(mode, 0)],
                else_operations: vec![action(mode, 1)],
            },
        ],
    );
    assert_eq!(result.actions.len(), 2);
    assert!(result.actions_are_isolated);
}

#[test]
fn loop_bounds_determine_action_isolation() {
    let mode = integer(1);
    let players = Register::new(3, ValueType::PlayerSet);
    for maximum in [1, 2] {
        let result = inspect(
            vec![players],
            vec![
                Operation::ConstInt {
                    out: mode,
                    value: 1,
                },
                Operation::ForEach {
                    collection: players,
                    item: Register::new(4, ValueType::Player),
                    maximum,
                    authority: crate::IterationAuthority::FiniteCollection,
                    operations: vec![action(mode, 0)],
                },
            ],
        );
        assert_eq!(result.actions.len(), 1);
        assert_eq!(result.actions_are_isolated, maximum == 1);
    }
}

#[test]
fn boolean_operand_facts_preserve_scope_and_unknown_values() {
    let source = Register::new(0, ValueType::Target);
    let region = Register::new(1, ValueType::Region);
    let player = Register::new(2, ValueType::Player);
    let parameter = Register::new(3, ValueType::Bool);
    let parent = Register::new(4, ValueType::Bool);
    let local = Register::new(5, ValueType::Bool);
    let computed = Register::new(6, ValueType::Bool);
    let captured = Register::new(7, ValueType::Bool);
    let number = integer(8);
    let movement = |flag| Operation::ApplyAction {
        kind: ActionKind::MoveAttachedObject,
        inputs: vec![source, region, player, flag],
        continuation_slot: None,
        item_bound: 1,
    };
    let program = Program {
        version: IR_VERSION,
        continuation_version: CONTINUATION_VERSION,
        kind: ProgramKind::Resolution,
        parameters: vec![source, region, player, parameter],
        captures: vec![crate::CaptureSpec {
            tag: 0,
            kind: crate::CaptureKind::ChosenValue,
            value_type: ValueType::Bool,
        }],
        required_capabilities: [Capability::CoreAction(ActionKind::MoveAttachedObject)].into(),
        operations: vec![
            Operation::ConstBool {
                out: parent,
                value: true,
            },
            Operation::If {
                condition: parameter,
                then_operations: vec![
                    Operation::ConstBool {
                        out: local,
                        value: false,
                    },
                    movement(local),
                    movement(parent),
                ],
                else_operations: vec![
                    Operation::ConstBool {
                        out: local,
                        value: true,
                    },
                    movement(local),
                ],
            },
            movement(parent),
            movement(parameter),
            Operation::ConstInt {
                out: number,
                value: 1,
            },
            Operation::CompareInt {
                out: computed,
                left: number,
                right: number,
                comparison: crate::IntegerComparison::Equal,
            },
            movement(computed),
            Operation::LoadCapture {
                out: captured,
                capture_tag: 0,
            },
            movement(captured),
            Operation::Return,
        ],
    };
    verify(&program, &NativeRegistry::default()).expect("verified boolean operand fixture");
    let result = inspect_invocations(&program);
    assert_eq!(
        result
            .actions
            .iter()
            .map(|action| action.boolean_inputs[3])
            .collect::<Vec<_>>(),
        vec![
            Some(false),
            Some(true),
            Some(true),
            Some(true),
            None,
            None,
            None
        ]
    );
    for action in result.actions {
        assert_eq!(action.integer_inputs, vec![None; 4]);
        assert_eq!(action.boolean_inputs[..3], [None; 3]);
    }
}

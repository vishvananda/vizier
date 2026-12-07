use std::collections::BTreeSet;

use crate::{
    ActionKind, ActionSuspension, ActionVisibility, CONTINUATION_VERSION, Capability, DurationKind,
    IR_VERSION, NativeRegistry, Operation, Program, ProgramKind, Register, ValueType, verify,
};

#[test]
fn dying_creature_exile_replacement_verifies() {
    let target = Register::new(0, ValueType::Target);
    let duration = Register::new(1, ValueType::Duration);
    let program = Program {
        version: IR_VERSION,
        continuation_version: CONTINUATION_VERSION,
        kind: ProgramKind::Resolution,
        parameters: vec![target],
        captures: Vec::new(),
        required_capabilities: BTreeSet::from([Capability::CoreAction(
            ActionKind::CreateDyingCreatureExileReplacement,
        )]),
        operations: vec![
            Operation::ConstDuration {
                out: duration,
                value: DurationKind::UntilEndOfTurn,
            },
            Operation::ApplyAction {
                kind: ActionKind::CreateDyingCreatureExileReplacement,
                inputs: vec![target, duration],
                continuation_slot: None,
                item_bound: 1,
            },
            Operation::Return,
        ],
    };

    verify(&program, &NativeRegistry::default()).expect("typed creature-death replacement program");
    let contract = ActionKind::CreateDyingCreatureExileReplacement.contract();
    assert_eq!(contract.inputs, &[ValueType::Target, ValueType::Duration]);
    assert_eq!(contract.visibility, ActionVisibility::Public);
    assert_eq!(contract.suspension, ActionSuspension::Never);
    assert_eq!(ActionKind::CreateDyingCreatureExileReplacement.tag(), 50);
    assert_eq!(
        ActionKind::from_tag(50),
        Some(ActionKind::CreateDyingCreatureExileReplacement)
    );
}

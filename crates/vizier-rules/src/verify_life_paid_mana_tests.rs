use std::collections::BTreeSet;

use crate::{
    ActionKind, ActionSuspension, ActionVisibility, CONTINUATION_VERSION, Capability, DurationKind,
    IR_VERSION, NativeRegistry, Operation, Program, ProgramKind, Register, ValueType, verify,
};

#[test]
fn life_paid_mana_permission_verifies_explicit_operands() {
    let player = Register::new(0, ValueType::Player);
    let life_cost = Register::new(1, ValueType::Int);
    let mana_kind = Register::new(2, ValueType::Int);
    let mana_amount = Register::new(3, ValueType::Int);
    let duration = Register::new(4, ValueType::Duration);
    let program = Program {
        version: IR_VERSION,
        continuation_version: CONTINUATION_VERSION,
        kind: ProgramKind::Resolution,
        parameters: vec![player],
        captures: Vec::new(),
        required_capabilities: BTreeSet::from([Capability::CoreAction(
            ActionKind::CreateLifePaidManaPermission,
        )]),
        operations: vec![
            Operation::ConstInt {
                out: life_cost,
                value: 1,
            },
            Operation::ConstInt {
                out: mana_kind,
                value: 5,
            },
            Operation::ConstInt {
                out: mana_amount,
                value: 1,
            },
            Operation::ConstDuration {
                out: duration,
                value: DurationKind::UntilEndOfTurn,
            },
            Operation::ApplyAction {
                kind: ActionKind::CreateLifePaidManaPermission,
                inputs: vec![player, life_cost, mana_kind, mana_amount, duration],
                continuation_slot: None,
                item_bound: 1,
            },
            Operation::Return,
        ],
    };

    verify(&program, &NativeRegistry::default()).expect("typed life-paid mana permission");
    let contract = ActionKind::CreateLifePaidManaPermission.contract();
    assert_eq!(
        contract.inputs,
        &[
            ValueType::Player,
            ValueType::Int,
            ValueType::Int,
            ValueType::Int,
            ValueType::Duration,
        ]
    );
    assert_eq!(contract.visibility, ActionVisibility::Public);
    assert_eq!(contract.suspension, ActionSuspension::Never);
    assert!(contract.required_capabilities.is_empty());
}

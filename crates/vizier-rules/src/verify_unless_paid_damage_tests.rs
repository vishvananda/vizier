use std::collections::BTreeSet;

use crate::{
    ActionKind, ActionSuspension, ActionVisibility, CONTINUATION_VERSION, Capability, IR_VERSION,
    MAXIMUM_BOUNDED_ITEMS, NativeRegistry, Operation, Program, ProgramKind, Register, SelectorKind,
    ValueType, verify,
};

fn unpreventable_damage_program(kind: ProgramKind) -> Program {
    let action = ActionKind::DealTargetDamageUnpreventableIfCreature;
    let target = Register::new(0, ValueType::Target);
    let amount = Register::new(1, ValueType::Int);
    Program {
        version: IR_VERSION,
        continuation_version: CONTINUATION_VERSION,
        kind,
        parameters: vec![target, amount],
        captures: Vec::new(),
        required_capabilities: BTreeSet::from([
            Capability::DamageProposal,
            Capability::CoreAction(action),
        ]),
        operations: vec![
            Operation::ApplyAction {
                kind: action,
                inputs: vec![target, amount],
                continuation_slot: None,
                item_bound: 1,
            },
            Operation::Return,
        ],
    }
}

fn each_player_damage_payment_program(kind: ProgramKind) -> Program {
    let action = ActionKind::DamageEachPlayerUnlessPlayerPays;
    let players = Register::new(0, ValueType::PlayerSet);
    let amount = Register::new(1, ValueType::Int);
    let colored_kind = Register::new(2, ValueType::Int);
    let generic_amount = Register::new(3, ValueType::Int);
    Program {
        version: IR_VERSION,
        continuation_version: CONTINUATION_VERSION,
        kind,
        parameters: Vec::new(),
        captures: Vec::new(),
        required_capabilities: BTreeSet::from([
            Capability::CandidateSelection,
            Capability::CostCalculation,
            Capability::CostPayment,
            Capability::DamageProposal,
            Capability::PlayerDecision,
            Capability::CoreAction(action),
        ]),
        operations: vec![
            Operation::Select {
                out: players,
                selector: SelectorKind::PlayersInTurnOrder,
                inputs: Vec::new(),
                maximum: MAXIMUM_BOUNDED_ITEMS,
            },
            Operation::ConstInt {
                out: amount,
                value: 1,
            },
            Operation::ConstInt {
                out: colored_kind,
                value: 2,
            },
            Operation::ConstInt {
                out: generic_amount,
                value: 3,
            },
            Operation::ApplyAction {
                kind: action,
                inputs: vec![players, amount, colored_kind, generic_amount],
                continuation_slot: Some(0),
                item_bound: MAXIMUM_BOUNDED_ITEMS,
            },
            Operation::Return,
        ],
    }
}

pub(super) fn assert_unpreventable_creature_damage_contract() {
    let action = ActionKind::DealTargetDamageUnpreventableIfCreature;
    assert_eq!(action.tag(), 93);
    assert_eq!(ActionKind::from_tag(93), Some(action));
    verify(
        &unpreventable_damage_program(ProgramKind::Resolution),
        &NativeRegistry::default(),
    )
    .expect("typed unpreventable damage");

    let contract = action.contract();
    assert_eq!(contract.visibility, ActionVisibility::Public);
    assert_eq!(contract.suspension, ActionSuspension::Never);
    assert_eq!(contract.inputs, &[ValueType::Target, ValueType::Int]);
    assert_eq!(
        contract.required_capabilities,
        &[Capability::DamageProposal]
    );
    // The engine only plans this action while resolving a spell.
    assert_eq!(contract.allowed_program_kinds, &[ProgramKind::Resolution]);
    assert!(
        verify(
            &unpreventable_damage_program(ProgramKind::TriggerResolution),
            &NativeRegistry::default(),
        )
        .is_err()
    );
}

pub(super) fn assert_each_player_damage_payment_contract() {
    let action = ActionKind::DamageEachPlayerUnlessPlayerPays;
    assert_eq!(action.tag(), 94);
    assert_eq!(ActionKind::from_tag(94), Some(action));
    verify(
        &each_player_damage_payment_program(ProgramKind::TriggerResolution),
        &NativeRegistry::default(),
    )
    .expect("typed each-player damage payment");

    let contract = action.contract();
    assert_eq!(contract.visibility, ActionVisibility::Public);
    assert_eq!(contract.suspension, ActionSuspension::TypedContinuation);
    assert_eq!(
        contract.inputs,
        &[
            ValueType::PlayerSet,
            ValueType::Int,
            ValueType::Int,
            ValueType::Int,
        ]
    );
    assert_eq!(
        contract.required_capabilities,
        &[
            Capability::CostCalculation,
            Capability::CostPayment,
            Capability::DamageProposal,
            Capability::PlayerDecision,
        ]
    );
    // The payment suspends per player, so a spell resolution cannot host it.
    assert_eq!(
        contract.allowed_program_kinds,
        &[ProgramKind::TriggerResolution]
    );
    assert!(
        verify(
            &each_player_damage_payment_program(ProgramKind::Resolution),
            &NativeRegistry::default(),
        )
        .is_err()
    );

    let mut missing_operand = each_player_damage_payment_program(ProgramKind::TriggerResolution);
    let Operation::ApplyAction { inputs, .. } = &mut missing_operand.operations[4] else {
        unreachable!("action operation")
    };
    inputs.pop();
    assert!(verify(&missing_operand, &NativeRegistry::default()).is_err());
}

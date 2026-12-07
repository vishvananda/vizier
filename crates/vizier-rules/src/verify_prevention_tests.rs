use std::collections::BTreeSet;

use crate::{
    ActionKind, ActionSuspension, ActionVisibility, CONTINUATION_VERSION, Capability, IR_VERSION,
    NativeRegistry, Operation, Program, ProgramKind, Register, ValueType, verify,
};

#[test]
fn prevention_effect_actions_verify_exact_contracts() {
    let target = Register::new(0, ValueType::Target);
    let player = Register::new(1, ValueType::Player);
    let cost = Register::new(2, ValueType::Int);
    let amount = Register::new(3, ValueType::Int);
    let program = Program {
        version: IR_VERSION,
        continuation_version: CONTINUATION_VERSION,
        kind: ProgramKind::Resolution,
        parameters: vec![target, player, cost, amount],
        captures: Vec::new(),
        required_capabilities: BTreeSet::from([
            Capability::CoreAction(ActionKind::CreatePreventionShield),
            Capability::CoreAction(ActionKind::CreateCombatDamagePrevention),
            Capability::CoreAction(ActionKind::CreateDamageRedirectionToPlayer),
        ]),
        operations: vec![
            Operation::ApplyAction {
                kind: ActionKind::CreatePreventionShield,
                inputs: vec![target, amount, cost, amount],
                continuation_slot: None,
                item_bound: 1,
            },
            Operation::ApplyAction {
                kind: ActionKind::CreateCombatDamagePrevention,
                inputs: Vec::new(),
                continuation_slot: None,
                item_bound: 1,
            },
            Operation::ApplyAction {
                kind: ActionKind::CreateDamageRedirectionToPlayer,
                inputs: vec![target, player, amount],
                continuation_slot: None,
                item_bound: 1,
            },
            Operation::Return,
        ],
    };

    verify(&program, &NativeRegistry::default()).expect("typed prevention-effect program");
    assert_eq!(
        ActionKind::CreatePreventionShield.contract().inputs,
        &[ValueType::Target, ValueType::Int]
    );
    assert_eq!(
        ActionKind::CreateCombatDamagePrevention.contract().inputs,
        &[]
    );
    assert_eq!(
        ActionKind::CreateDamageRedirectionToPlayer
            .contract()
            .inputs,
        &[ValueType::Target, ValueType::Player, ValueType::Int]
    );
    for kind in [
        ActionKind::CreatePreventionShield,
        ActionKind::CreateCombatDamagePrevention,
        ActionKind::CreateDamageRedirectionToPlayer,
    ] {
        assert_eq!(kind.contract().visibility, ActionVisibility::RulesAuthority);
        assert_eq!(kind.contract().suspension, ActionSuspension::Never);
    }
}

#[test]
fn chosen_source_prevention_actions_verify_exact_contracts() {
    let target = Register::new(0, ValueType::Target);
    let filter_kind = Register::new(1, ValueType::Int);
    let filter_mask = Register::new(2, ValueType::Int);
    let gain_life = Register::new(3, ValueType::Bool);
    let unprevented = Register::new(4, ValueType::Int);
    let program = Program {
        version: IR_VERSION,
        continuation_version: CONTINUATION_VERSION,
        kind: ProgramKind::Resolution,
        parameters: vec![target, filter_kind, filter_mask, gain_life, unprevented],
        captures: Vec::new(),
        required_capabilities: BTreeSet::from([
            Capability::CandidateSelection,
            Capability::PlayerDecision,
            Capability::CoreAction(ActionKind::CreateChosenSourceDamagePrevention),
            Capability::CoreAction(ActionKind::CreateChosenSourceDamageRedirection),
            Capability::CoreAction(ActionKind::CreateUnblockedCombatDamagePrevention),
        ]),
        operations: vec![
            Operation::ApplyAction {
                kind: ActionKind::CreateChosenSourceDamagePrevention,
                inputs: vec![filter_kind, filter_mask, gain_life],
                continuation_slot: Some(0),
                item_bound: 1,
            },
            Operation::ApplyAction {
                kind: ActionKind::CreateChosenSourceDamageRedirection,
                inputs: vec![target],
                continuation_slot: Some(1),
                item_bound: 1,
            },
            Operation::ApplyAction {
                kind: ActionKind::CreateUnblockedCombatDamagePrevention,
                inputs: vec![unprevented],
                continuation_slot: Some(2),
                item_bound: 1,
            },
            Operation::Return,
        ],
    };

    verify(&program, &NativeRegistry::default()).expect("typed chosen-source prevention program");
    assert_eq!(
        ActionKind::CreateChosenSourceDamagePrevention
            .contract()
            .inputs,
        &[ValueType::Int, ValueType::Int, ValueType::Bool]
    );
    assert_eq!(
        ActionKind::CreateChosenSourceDamageRedirection
            .contract()
            .inputs,
        &[ValueType::Target]
    );
    assert_eq!(
        ActionKind::CreateUnblockedCombatDamagePrevention
            .contract()
            .inputs,
        &[ValueType::Int]
    );
    for kind in [
        ActionKind::CreateChosenSourceDamagePrevention,
        ActionKind::CreateChosenSourceDamageRedirection,
        ActionKind::CreateUnblockedCombatDamagePrevention,
    ] {
        assert_eq!(kind.contract().visibility, ActionVisibility::RulesAuthority);
        assert_eq!(
            kind.contract().suspension,
            ActionSuspension::TypedContinuation
        );
    }
}

use std::collections::BTreeSet;

use crate::{
    ActionKind, CONTINUATION_VERSION, Capability, IR_VERSION, NativeRegistry, Operation, Program,
    ProgramKind, Register, ValueType, verify,
};

#[test]
fn new_actions_have_distinct_verified_contracts() {
    assert_eq!(ActionKind::from_tag(96), None);
    for (action, types, tag) in [
        (
            ActionKind::InspectHand,
            vec![ValueType::Player, ValueType::Player, ValueType::Bool],
            12,
        ),
        (
            ActionKind::RelocateObject,
            vec![
                ValueType::Target,
                ValueType::Region,
                ValueType::Player,
                ValueType::Ability,
                ValueType::Int,
                ValueType::Bool,
                ValueType::Bool,
            ],
            95,
        ),
        (
            ActionKind::ExileTopForPlay,
            vec![ValueType::Player, ValueType::Int, ValueType::Duration],
            264,
        ),
        (
            ActionKind::RandomlyExileTopCards,
            vec![
                ValueType::Player,
                ValueType::Region,
                ValueType::Region,
                ValueType::Int,
                ValueType::Int,
            ],
            97,
        ),
    ] {
        assert_eq!(ActionKind::from_tag(tag), Some(action));
        assert_eq!(action.tag(), tag);
        let parameters = types
            .into_iter()
            .enumerate()
            .map(|(index, kind)| Register::new(u16::try_from(index).unwrap(), kind))
            .collect::<Vec<_>>();
        let mut capabilities = BTreeSet::from([Capability::CoreAction(action)]);
        capabilities.extend(action.contract().required_capabilities);
        let mut program = Program {
            version: IR_VERSION,
            continuation_version: CONTINUATION_VERSION,
            kind: ProgramKind::Resolution,
            parameters: parameters.clone(),
            captures: Vec::new(),
            required_capabilities: capabilities,
            operations: vec![
                Operation::ApplyAction {
                    kind: action,
                    inputs: parameters,
                    continuation_slot: None,
                    item_bound: 1,
                },
                Operation::Return,
            ],
        };
        verify(&program, &NativeRegistry::default()).expect("registered typed action");
        program.version = IR_VERSION - 1;
        assert!(verify(&program, &NativeRegistry::default()).is_err());
        program.version = IR_VERSION;
        let Operation::ApplyAction { inputs, .. } = &mut program.operations[0] else {
            unreachable!()
        };
        inputs.pop();
        assert!(verify(&program, &NativeRegistry::default()).is_err());
    }
    unless_paid_damage::assert_unpreventable_creature_damage_contract();
    unless_paid_damage::assert_each_player_damage_payment_contract();
}

#[path = "verify_unless_paid_damage_tests.rs"]
mod unless_paid_damage;

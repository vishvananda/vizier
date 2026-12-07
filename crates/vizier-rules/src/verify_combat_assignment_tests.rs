use std::collections::BTreeSet;

use crate::{
    ActionKind, ActionSuspension, ActionVisibility, CONTINUATION_VERSION, Capability, IR_VERSION,
    MAXIMUM_BOUNDED_ITEMS, NativeRegistry, Operation, Program, ProgramKind, Register, ValueType,
    verify,
};

#[test]
fn rule_metadata_and_scalar_object_sets_have_exact_contracts() {
    let source = Register::new(0, ValueType::Object);
    let objects = Register::new(1, ValueType::ObjectSet);
    let program = Program {
        version: IR_VERSION,
        continuation_version: CONTINUATION_VERSION,
        kind: ProgramKind::Resolution,
        parameters: vec![source],
        captures: vec![],
        required_capabilities: BTreeSet::new(),
        operations: vec![
            Operation::AsObjectSet {
                out: objects,
                input: source,
            },
            Operation::Return,
        ],
    };
    let report = verify(&program, &NativeRegistry::default()).unwrap();
    assert_eq!(
        report.worst_case_work,
        crate::work_price::CONSTANT + crate::work_price::TERMINATOR
    );
    for value_type in [ValueType::Player, ValueType::Target, ValueType::ObjectSet] {
        let wrong = Register::new(0, value_type);
        let mut invalid = program.clone();
        invalid.parameters[0] = wrong;
        invalid.operations[0] = Operation::AsObjectSet {
            out: objects,
            input: wrong,
        };
        assert!(verify(&invalid, &NativeRegistry::default()).is_err());
    }
    for value_type in [ValueType::CapturedRule, ValueType::CombatMembership] {
        let mut invalid = program.clone();
        invalid.parameters.push(Register::new(2, value_type));
        assert!(verify(&invalid, &NativeRegistry::default()).is_err());
        invalid.parameters.pop();
        invalid.captures.push(crate::CaptureSpec {
            tag: 1,
            kind: crate::CaptureKind::ChosenValue,
            value_type,
        });
        assert!(verify(&invalid, &NativeRegistry::default()).is_err());
    }
}

#[test]
fn combat_loss_actions_verify_typed_bounded_non_suspending_contracts() {
    for (action, types, visibility) in [
        (
            ActionKind::CreateRuleEffect,
            vec![
                ValueType::CapturedRule,
                ValueType::Target,
                ValueType::Duration,
            ],
            ActionVisibility::RulesAuthority,
        ),
        (
            ActionKind::ChangeCombatMembership,
            vec![ValueType::CombatMembership, ValueType::ObjectSet],
            ActionVisibility::Public,
        ),
    ] {
        let parameters = types
            .iter()
            .enumerate()
            .map(|(index, kind)| Register::new(u16::try_from(index).unwrap(), *kind))
            .collect::<Vec<_>>();
        let program = Program {
            version: IR_VERSION,
            continuation_version: CONTINUATION_VERSION,
            kind: ProgramKind::TriggerResolution,
            parameters: parameters[1..].to_vec(),
            captures: Vec::new(),
            required_capabilities: BTreeSet::from([Capability::CoreAction(action)]),
            operations: vec![
                if action == ActionKind::CreateRuleEffect {
                    Operation::ConstCapturedRule {
                        out: parameters[0],
                        value: crate::CapturedRuleKind::CantBlock,
                    }
                } else {
                    Operation::ConstCombatMembership {
                        out: parameters[0],
                        value: crate::CombatMembershipKind::BecomeUnblocked,
                    }
                },
                Operation::ApplyAction {
                    kind: action,
                    inputs: parameters,
                    continuation_slot: None,
                    item_bound: 1,
                },
                Operation::Return,
            ],
        };
        verify(&program, &NativeRegistry::default()).expect("typed combat action");
        assert_eq!(action.contract().inputs, types);
        assert_eq!(action.contract().visibility, visibility);
        assert_eq!(action.contract().suspension, ActionSuspension::Never);
        assert_eq!(
            (action.contract().base_work, action.contract().per_item_work),
            (2, 1)
        );
        assert_eq!(ActionKind::from_tag(action.tag()), Some(action));
        for fault in 0..7 {
            let mut invalid = program.clone();
            match fault {
                0 => invalid.kind = ProgramKind::ActivatedCost,
                1 => invalid.required_capabilities.clear(),
                _ => {
                    let Operation::ApplyAction {
                        inputs,
                        continuation_slot,
                        item_bound,
                        ..
                    } = &mut invalid.operations[1]
                    else {
                        unreachable!()
                    };
                    match fault {
                        2 => {
                            inputs.pop();
                        }
                        3 => *continuation_slot = Some(0),
                        4 => *item_bound = 0,
                        5 => *item_bound = MAXIMUM_BOUNDED_ITEMS + 1,
                        6 => {
                            let wrong = Register::new(1, ValueType::Player);
                            invalid.parameters[0] = wrong;
                            inputs[1] = wrong;
                        }
                        _ => unreachable!(),
                    }
                }
            }
            assert!(
                verify(&invalid, &NativeRegistry::default()).is_err(),
                "{action:?}: fault {fault}"
            );
        }
    }
}

#[test]
fn combat_assignment_actions_verify_exact_contracts() {
    let cases = [
        (
            ActionKind::ReassignCombatBlocks,
            Some(0),
            MAXIMUM_BOUNDED_ITEMS,
            BTreeSet::from([
                Capability::CandidateSelection,
                Capability::PlayerDecision,
                Capability::CoreAction(ActionKind::ReassignCombatBlocks),
            ]),
            ActionSuspension::TypedContinuation,
        ),
        (
            ActionKind::ForceTargetBlocksAllAttackers,
            None,
            2,
            BTreeSet::from([Capability::CoreAction(
                ActionKind::ForceTargetBlocksAllAttackers,
            )]),
            ActionSuspension::Never,
        ),
    ];

    for (kind, continuation_slot, item_bound, required_capabilities, suspension) in cases {
        let inputs = kind
            .contract()
            .inputs
            .iter()
            .enumerate()
            .map(|(index, value_type)| Register::new(u16::try_from(index).unwrap(), *value_type))
            .collect::<Vec<_>>();
        let program = Program {
            version: IR_VERSION,
            continuation_version: CONTINUATION_VERSION,
            kind: ProgramKind::Resolution,
            parameters: inputs.clone(),
            captures: Vec::new(),
            required_capabilities,
            operations: vec![
                Operation::ApplyAction {
                    kind,
                    inputs,
                    continuation_slot,
                    item_bound,
                },
                Operation::Return,
            ],
        };
        verify(&program, &NativeRegistry::default()).expect("typed combat-assignment action");
        assert_eq!(
            kind.contract().inputs,
            if kind == ActionKind::ReassignCombatBlocks {
                &[ValueType::TargetSet, ValueType::Bool] as &[_]
            } else {
                &[ValueType::Target]
            }
        );
        assert_eq!(
            kind.contract().allowed_program_kinds,
            &[ProgramKind::Resolution]
        );
        assert_eq!(kind.contract().visibility, ActionVisibility::Public);
        assert_eq!(kind.contract().suspension, suspension);
    }
}

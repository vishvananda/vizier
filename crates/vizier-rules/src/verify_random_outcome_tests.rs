use std::collections::BTreeSet;

use crate::{
    ActionKind, ActionSuspension, ActionVisibility, CONTINUATION_VERSION, Capability, IR_VERSION,
    NativeRegistry, Operation, Program, ProgramKind, Register, ValueType, verify,
};

#[test]
fn random_outcome_actions_verify_exact_contracts() {
    let cases = [
        (
            ActionKind::ResolveRandomBinaryOutcome,
            Register::new(0, ValueType::Ability),
            ValueType::Ability,
        ),
        (
            ActionKind::ChangeCombatMembership,
            Register::new(0, ValueType::ObjectSet),
            ValueType::ObjectSet,
        ),
    ];
    for (kind, input, value_type) in cases {
        for program_kind in [ProgramKind::Resolution, ProgramKind::TriggerResolution] {
            let mut parameters = vec![input];
            let mut operations = Vec::new();
            let mut inputs = vec![input];
            if kind == ActionKind::ChangeCombatMembership {
                let change = Register::new(1, ValueType::CombatMembership);
                operations.push(Operation::ConstCombatMembership {
                    out: change,
                    value: crate::CombatMembershipKind::Remove,
                });
                inputs.insert(0, change);
            } else {
                let repeating = Register::new(1, ValueType::Bool);
                parameters.push(repeating);
                inputs.push(repeating);
            }
            operations.extend([
                Operation::ApplyAction {
                    kind,
                    inputs,
                    continuation_slot: None,
                    item_bound: 1,
                },
                Operation::Return,
            ]);
            let program = Program {
                version: IR_VERSION,
                continuation_version: CONTINUATION_VERSION,
                kind: program_kind,
                parameters,
                captures: Vec::new(),
                required_capabilities: BTreeSet::from([Capability::CoreAction(kind)]),
                operations,
            };
            verify(&program, &NativeRegistry::default()).expect("typed random outcome action");
            let mut missing_capability = program;
            missing_capability.required_capabilities.clear();
            assert!(
                verify(&missing_capability, &NativeRegistry::default()).is_err(),
                "{kind:?} must declare its core-action capability"
            );
        }
        let contract = kind.contract();
        let mut types = vec![value_type];
        if kind == ActionKind::ChangeCombatMembership {
            types.insert(0, ValueType::CombatMembership);
        } else {
            types.push(ValueType::Bool);
        }
        assert_eq!(contract.inputs, types);
        assert_eq!(
            contract.allowed_program_kinds,
            &[ProgramKind::Resolution, ProgramKind::TriggerResolution]
        );
        assert_eq!(contract.visibility, ActionVisibility::Public);
        assert_eq!(contract.suspension, ActionSuspension::Never);
    }
}

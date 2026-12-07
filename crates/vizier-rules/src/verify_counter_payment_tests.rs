use std::collections::BTreeSet;

use crate::{
    ActionKind, ActionSuspension, ActionVisibility, CONTINUATION_VERSION, Capability, IR_VERSION,
    NativeRegistry, Operation, Program, ProgramKind, Register, ValueType, verify,
};

fn counter_payment_program(kind: ProgramKind) -> Program {
    let target = Register::new(0, ValueType::Target);
    let amount = Register::new(1, ValueType::Int);
    let tap_mana_lands_if_unpaid = Register::new(2, ValueType::Bool);
    let empty_mana_pool_if_unpaid = Register::new(3, ValueType::Bool);
    Program {
        version: IR_VERSION,
        continuation_version: CONTINUATION_VERSION,
        kind,
        parameters: vec![
            target,
            amount,
            tap_mana_lands_if_unpaid,
            empty_mana_pool_if_unpaid,
        ],
        captures: Vec::new(),
        required_capabilities: BTreeSet::from([
            Capability::CostCalculation,
            Capability::CostPayment,
            Capability::PlayerDecision,
            Capability::CoreAction(ActionKind::CounterTargetUnlessControllerPays),
        ]),
        operations: vec![
            Operation::ApplyAction {
                kind: ActionKind::CounterTargetUnlessControllerPays,
                inputs: vec![
                    target,
                    amount,
                    tap_mana_lands_if_unpaid,
                    empty_mana_pool_if_unpaid,
                ],
                continuation_slot: Some(0),
                item_bound: 1,
            },
            Operation::Return,
        ],
    }
}

#[test]
fn counter_payment_action_verifies_its_exact_contract() {
    crate::counter::crystal_tests::crystal_identity_preserves_existing_tags_and_counter_choices();
    crate::counter::oil_tests::oil_has_a_distinct_stable_tag_and_source_article();
    for kind in [ProgramKind::Resolution, ProgramKind::TriggerResolution] {
        verify(&counter_payment_program(kind), &NativeRegistry::default())
            .expect("typed counter-payment decision");
    }

    let contract = ActionKind::CounterTargetUnlessControllerPays.contract();
    assert_eq!(contract.visibility, ActionVisibility::Public);
    assert_eq!(contract.suspension, ActionSuspension::TypedContinuation);
    assert_eq!(
        contract.inputs,
        &[
            ValueType::Target,
            ValueType::Int,
            ValueType::Bool,
            ValueType::Bool,
        ]
    );
    assert_eq!(
        contract.required_capabilities,
        &[
            Capability::CostCalculation,
            Capability::CostPayment,
            Capability::PlayerDecision,
        ]
    );
}

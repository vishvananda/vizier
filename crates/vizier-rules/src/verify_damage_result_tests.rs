use std::collections::BTreeSet;

use crate::{
    ActionKind, ActionSuspension, ActionVisibility, CONTINUATION_VERSION, Capability, IR_VERSION,
    NativeRegistry, Operation, Program, ProgramKind, ProposalKind, Register, ValueType, verify,
};

#[test]
fn damage_result_life_gain_verifies_as_a_typed_sequence() {
    let target = Register::new(0, ValueType::Target);
    let amount = Register::new(1, ValueType::Int);
    let player = Register::new(2, ValueType::Player);
    let result = Register::new(3, ValueType::DamageResult);
    let program = Program {
        version: IR_VERSION,
        continuation_version: CONTINUATION_VERSION,
        kind: ProgramKind::Resolution,
        parameters: vec![target, amount, player],
        captures: Vec::new(),
        required_capabilities: BTreeSet::from([
            Capability::DamageProposal,
            Capability::CoreAction(ActionKind::GainLifeEqualToDamageDealtBoundedByRecipient),
        ]),
        operations: vec![
            Operation::ProposeEventWithResult {
                out: result,
                kind: ProposalKind::Damage,
                inputs: vec![target, amount],
            },
            Operation::ApplyAction {
                kind: ActionKind::GainLifeEqualToDamageDealtBoundedByRecipient,
                inputs: vec![player, result, target],
                continuation_slot: None,
                item_bound: 1,
            },
            Operation::Return,
        ],
    };

    verify(&program, &NativeRegistry::default()).expect("typed damage-result program");
    let contract = ActionKind::GainLifeEqualToDamageDealtBoundedByRecipient.contract();
    assert_eq!(
        contract.inputs,
        &[
            ValueType::Player,
            ValueType::DamageResult,
            ValueType::Target
        ]
    );
    assert_eq!(contract.visibility, ActionVisibility::Public);
    assert_eq!(contract.suspension, ActionSuspension::Never);
    assert_eq!(
        ActionKind::GainLifeEqualToDamageDealtBoundedByRecipient.tag(),
        51
    );
    assert_eq!(
        ActionKind::from_tag(51),
        Some(ActionKind::GainLifeEqualToDamageDealtBoundedByRecipient)
    );
}

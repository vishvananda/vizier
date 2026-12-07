use super::*;
use vizier_rules::{
    CONTINUATION_VERSION, Capability, IR_VERSION, ProgramKind, ProposalKind, ValueType,
};

#[test]
fn damage_result_program_round_trips() {
    crate::rules_text::decodes_chosen_x_damage_and_controller_gain();
    crate::rules_text::rejects_unbound_amount_and_wrong_life_recipient();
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
    let mut encoder = Encoder::default();
    encode_program(&mut encoder, &program).expect("encode damage-result program");
    let bytes = encoder.finish();
    let mut decoder = Decoder::new(&bytes).expect("damage-result decoder");

    assert_eq!(
        decode_program(&mut decoder).expect("decode damage-result program"),
        program
    );
    decoder.finish().expect("complete program");
}

use super::*;
use vizier_rules::{
    CONTINUATION_VERSION, Capability, IR_VERSION, ProgramKind, QueryKind, ValueType,
};

#[test]
fn filtered_turn_damage_and_checked_multiply_round_trip() {
    let player = Register::new(0, ValueType::Player);
    let permanent_type = Register::new(1, ValueType::Int);
    let damage = Register::new(2, ValueType::Int);
    let multiplier = Register::new(3, ValueType::Int);
    let amount = Register::new(4, ValueType::Int);
    let program = Program {
        version: IR_VERSION,
        continuation_version: CONTINUATION_VERSION,
        kind: ProgramKind::Resolution,
        parameters: vec![player],
        captures: Vec::new(),
        required_capabilities: BTreeSet::from([Capability::StateQuery]),
        operations: vec![
            Operation::ConstInt {
                out: permanent_type,
                value: 1,
            },
            Operation::Query {
                out: damage,
                kind: QueryKind::PlayerDamageByPermanentTypeThisTurn,
                inputs: vec![player, permanent_type],
            },
            Operation::ConstInt {
                out: multiplier,
                value: 2,
            },
            Operation::CheckedMultiply {
                out: amount,
                left: damage,
                right: multiplier,
            },
            Operation::Return,
        ],
    };
    let mut encoder = Encoder::default();
    encode_program(&mut encoder, &program).expect("encoded filtered turn damage program");
    let bytes = encoder.finish();
    let mut decoder = Decoder::new(&bytes).expect("program decoder");

    assert_eq!(
        decode_program(&mut decoder).expect("decoded filtered turn damage program"),
        program
    );
    decoder.finish().expect("complete program");
}

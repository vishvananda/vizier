use super::*;

#[test]
fn characteristic_expression_program_round_trips_checked_arithmetic_and_definition() {
    let source = Register::new(0, ValueType::Object);
    let slot = Register::new(1, ValueType::Int);
    let default = Register::new(2, ValueType::Int);
    let stored = Register::new(3, ValueType::Int);
    let seven = Register::new(4, ValueType::Int);
    let toughness = Register::new(5, ValueType::Int);
    let has_power = Register::new(6, ValueType::Bool);
    let has_toughness = Register::new(7, ValueType::Bool);
    let program = Program {
        version: IR_VERSION,
        continuation_version: CONTINUATION_VERSION,
        kind: ProgramKind::ContinuousContribution,
        parameters: vec![source],
        captures: Vec::new(),
        required_capabilities: BTreeSet::from([Capability::StateQuery]),
        operations: vec![
            Operation::ConstInt {
                out: slot,
                value: 0,
            },
            Operation::ConstInt {
                out: default,
                value: 0,
            },
            Operation::Query {
                out: stored,
                kind: vizier_rules::QueryKind::ObjectStoredInteger,
                inputs: vec![source, slot, default],
            },
            Operation::ConstInt {
                out: seven,
                value: 7,
            },
            Operation::CheckedSubtract {
                out: toughness,
                left: seven,
                right: stored,
            },
            Operation::ConstBool {
                out: has_power,
                value: true,
            },
            Operation::ConstBool {
                out: has_toughness,
                value: true,
            },
            Operation::EmitContribution {
                kind: ContributionKind::DefinePowerToughness,
                inputs: vec![has_power, stored, has_toughness, toughness],
            },
            Operation::Return,
        ],
    };
    let mut encoder = Encoder::default();
    encode_program(&mut encoder, &program).expect("encoded characteristic program");
    let bytes = encoder.finish();
    let mut decoder = Decoder::new(&bytes).expect("characteristic program decoder");

    assert_eq!(
        decode_program(&mut decoder).expect("decoded characteristic program"),
        program
    );
    decoder.finish().expect("complete characteristic program");
}

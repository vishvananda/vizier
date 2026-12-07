use super::*;
use vizier_rules::{CONTINUATION_VERSION, Capability, IR_VERSION, ProgramKind, ValueType};

#[test]
fn dying_creature_exile_replacement_round_trips() {
    let target = Register::new(0, ValueType::Target);
    let duration = Register::new(1, ValueType::Duration);
    let program = Program {
        version: IR_VERSION,
        continuation_version: CONTINUATION_VERSION,
        kind: ProgramKind::Resolution,
        parameters: vec![target],
        captures: Vec::new(),
        required_capabilities: BTreeSet::from([Capability::CoreAction(
            ActionKind::CreateDyingCreatureExileReplacement,
        )]),
        operations: vec![
            Operation::ConstDuration {
                out: duration,
                value: DurationKind::UntilEndOfTurn,
            },
            Operation::ApplyAction {
                kind: ActionKind::CreateDyingCreatureExileReplacement,
                inputs: vec![target, duration],
                continuation_slot: None,
                item_bound: 1,
            },
            Operation::Return,
        ],
    };
    let mut encoder = Encoder::default();
    encode_program(&mut encoder, &program).expect("encode creature-death replacement program");
    let bytes = encoder.finish();
    let mut decoder = Decoder::new(&bytes).expect("creature-death replacement decoder");

    assert_eq!(
        decode_program(&mut decoder).expect("decode creature-death replacement program"),
        program
    );
    decoder.finish().expect("complete program");
}

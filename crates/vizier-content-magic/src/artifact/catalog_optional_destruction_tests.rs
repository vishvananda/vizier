use super::*;
use vizier_rules::{
    CONTINUATION_VERSION, Capability, IR_VERSION, ProgramKind, QueryKind, ValueType,
};

#[test]
fn region_gated_optional_destruction_round_trips() {
    let player = Register::new(0, ValueType::Player);
    let source = Register::new(1, ValueType::Object);
    let battlefield = Register::new(2, ValueType::Region);
    let source_is_present = Register::new(3, ValueType::Bool);
    let candidates = Register::new(4, ValueType::ObjectSet);
    let regeneration_allowed = Register::new(5, ValueType::Bool);
    let optional = Register::new(6, ValueType::Bool);
    let program = Program {
        version: IR_VERSION,
        continuation_version: CONTINUATION_VERSION,
        kind: ProgramKind::Resolution,
        parameters: vec![player, source, battlefield],
        captures: Vec::new(),
        required_capabilities: BTreeSet::from([
            Capability::StateQuery,
            Capability::CandidateSelection,
            Capability::PlayerDecision,
            Capability::CoreAction(ActionKind::ChooseAndDestroyOneObject),
        ]),
        operations: vec![
            Operation::Query {
                out: source_is_present,
                kind: QueryKind::ObjectInRegion,
                inputs: vec![source, battlefield],
            },
            Operation::Select {
                out: candidates,
                selector: SelectorKind::ObjectsInRegion,
                inputs: vec![battlefield],
                maximum: 32,
            },
            Operation::ConstBool {
                out: regeneration_allowed,
                value: true,
            },
            Operation::ConstBool {
                out: optional,
                value: true,
            },
            Operation::If {
                condition: source_is_present,
                then_operations: vec![Operation::ApplyAction {
                    kind: ActionKind::ChooseAndDestroyOneObject,
                    inputs: vec![player, candidates, regeneration_allowed, optional],
                    continuation_slot: Some(0),
                    item_bound: 32,
                }],
                else_operations: Vec::new(),
            },
            Operation::Return,
        ],
    };
    let mut encoder = Encoder::default();
    encode_program(&mut encoder, &program).expect("encode optional-destruction program");
    let bytes = encoder.finish();
    let mut decoder = Decoder::new(&bytes).expect("optional-destruction decoder");

    assert_eq!(
        decode_program(&mut decoder).expect("decode optional-destruction program"),
        program
    );
    decoder.finish().expect("complete program");
}

use super::*;
use vizier_rules::{
    CONTINUATION_VERSION, Capability, CaptureKind, CaptureSpec, ContributionKind, DurationKind,
    IR_VERSION, IterationAuthority, ProgramKind, ValueType,
};

#[test]
fn unique_life_leader_controller_programs_round_trip() {
    let source = Register::new(0, ValueType::Object);
    let ability = Register::new(1, ValueType::Ability);
    let players = Register::new(2, ValueType::PlayerSet);
    let leaders = Register::new(3, ValueType::PlayerSet);
    let leader = Register::new(4, ValueType::Player);
    let controller = Register::new(5, ValueType::Target);
    let duration = Register::new(6, ValueType::Duration);
    let captures = vec![
        CaptureSpec {
            tag: 0,
            kind: CaptureKind::SourceAtCreation,
            value_type: ValueType::Object,
        },
        CaptureSpec {
            tag: 1,
            kind: CaptureKind::ChosenValue,
            value_type: ValueType::Target,
        },
    ];
    let resolution = Program {
        version: IR_VERSION,
        continuation_version: CONTINUATION_VERSION,
        kind: ProgramKind::TriggerResolution,
        parameters: vec![source, ability],
        captures: captures.clone(),
        required_capabilities: BTreeSet::from([
            Capability::CandidateSelection,
            Capability::CoreAction(ActionKind::CreateContinuousEffect),
        ]),
        operations: vec![
            Operation::Select {
                out: players,
                selector: SelectorKind::PlayersInTurnOrder,
                inputs: Vec::new(),
                maximum: 16,
            },
            Operation::Select {
                out: leaders,
                selector: SelectorKind::PlayersInSetWithUniqueGreatestLifeTotal,
                inputs: vec![players],
                maximum: 1,
            },
            Operation::ForEach {
                collection: leaders,
                item: leader,
                maximum: 1,
                authority: IterationAuthority::FiniteCollection,
                operations: vec![
                    Operation::AsTarget {
                        out: controller,
                        input: leader,
                    },
                    Operation::Capture {
                        capture_tag: 0,
                        value: source,
                    },
                    Operation::Capture {
                        capture_tag: 1,
                        value: controller,
                    },
                    Operation::ConstDuration {
                        out: duration,
                        value: DurationKind::Permanent,
                    },
                    Operation::ApplyAction {
                        kind: ActionKind::CreateContinuousEffect,
                        inputs: vec![ability, duration],
                        continuation_slot: None,
                        item_bound: 1,
                    },
                ],
            },
            Operation::Return,
        ],
    };
    let captured_controller = Register::new(0, ValueType::Target);
    let contribution = Program {
        version: IR_VERSION,
        continuation_version: CONTINUATION_VERSION,
        kind: ProgramKind::ContinuousContribution,
        parameters: Vec::new(),
        captures,
        required_capabilities: BTreeSet::new(),
        operations: vec![
            Operation::LoadCapture {
                out: captured_controller,
                capture_tag: 1,
            },
            Operation::EmitContribution {
                kind: ContributionKind::SetControllerToCapturedPlayer,
                inputs: vec![captured_controller],
            },
            Operation::Return,
        ],
    };

    for program in [resolution, contribution] {
        let mut encoder = Encoder::default();
        encode_program(&mut encoder, &program).expect("encode controller program");
        let bytes = encoder.finish();
        let mut decoder = Decoder::new(&bytes).expect("controller program decoder");
        assert_eq!(
            decode_program(&mut decoder).expect("decode controller program"),
            program
        );
        decoder.finish().expect("complete controller program");
    }
}

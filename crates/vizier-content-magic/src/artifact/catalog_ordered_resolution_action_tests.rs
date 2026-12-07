use std::collections::BTreeSet;

use super::*;
use vizier_rules::{CONTINUATION_VERSION, Capability, IR_VERSION, ProgramKind, ValueType};

#[test]
fn ordered_resolution_actions_round_trip() {
    for (kind, program_kind, input_type, dependencies) in [
        (
            ActionKind::PartitionDefendersAndRestrictBlocks,
            ProgramKind::TriggerResolution,
            ValueType::Player,
            &[Capability::CandidateSelection, Capability::PlayerDecision] as &[_],
        ),
        (
            ActionKind::CreateRandomPileBlockDeclarationReplacement,
            ProgramKind::Resolution,
            ValueType::Player,
            &[],
        ),
        (
            ActionKind::ControlPlayerToPlayChosenHandCard,
            ProgramKind::Resolution,
            ValueType::Player,
            &[Capability::CandidateSelection, Capability::PlayerDecision],
        ),
    ] {
        let input = Register::new(0, input_type);
        let mut required_capabilities = dependencies.iter().copied().collect::<BTreeSet<_>>();
        required_capabilities.insert(Capability::CoreAction(kind));
        let program = Program {
            version: IR_VERSION,
            continuation_version: CONTINUATION_VERSION,
            kind: program_kind,
            parameters: vec![input],
            captures: Vec::new(),
            required_capabilities,
            operations: vec![
                Operation::ApplyAction {
                    kind,
                    inputs: vec![input],
                    continuation_slot: match kind.contract().suspension {
                        vizier_rules::ActionSuspension::Never => None,
                        vizier_rules::ActionSuspension::TypedContinuation
                        | vizier_rules::ActionSuspension::TypedContinuationWithCaptures(_) => {
                            Some(0)
                        }
                    },
                    item_bound: 16,
                },
                Operation::Return,
            ],
        };
        let mut encoder = Encoder::default();
        encode_program(&mut encoder, &program).expect("encoded ordered resolution action");
        let bytes = encoder.finish();
        let mut decoder = Decoder::new(&bytes).expect("ordered resolution action decoder");

        assert_eq!(
            decode_program(&mut decoder).expect("decoded ordered resolution action"),
            program
        );
        decoder.finish().expect("complete program");
    }
}

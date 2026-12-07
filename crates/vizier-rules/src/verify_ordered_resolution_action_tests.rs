use std::collections::BTreeSet;

use crate::{
    ActionKind, ActionSuspension, CONTINUATION_VERSION, Capability, IR_VERSION, NativeRegistry,
    Operation, Program, ProgramKind, Register, ValueType, verify,
};

fn action_program(
    kind: ActionKind,
    program_kind: ProgramKind,
    parameter_type: ValueType,
    required_capabilities: &[Capability],
) -> Program {
    let input = Register::new(0, parameter_type);
    let mut capabilities = required_capabilities
        .iter()
        .copied()
        .collect::<BTreeSet<_>>();
    capabilities.insert(Capability::CoreAction(kind));
    Program {
        version: IR_VERSION,
        continuation_version: CONTINUATION_VERSION,
        kind: program_kind,
        parameters: vec![input],
        captures: Vec::new(),
        required_capabilities: capabilities,
        operations: vec![
            Operation::ApplyAction {
                kind,
                inputs: vec![input],
                continuation_slot: match kind.contract().suspension {
                    ActionSuspension::Never => None,
                    ActionSuspension::TypedContinuation
                    | ActionSuspension::TypedContinuationWithCaptures(_) => Some(0),
                },
                item_bound: 16,
            },
            Operation::Return,
        ],
    }
}

#[test]
fn ordered_resolution_actions_verify_exact_operands_and_continuations() {
    let programs = [
        action_program(
            ActionKind::PartitionDefendersAndRestrictBlocks,
            ProgramKind::TriggerResolution,
            ValueType::Player,
            &[Capability::CandidateSelection, Capability::PlayerDecision],
        ),
        action_program(
            ActionKind::CreateRandomPileBlockDeclarationReplacement,
            ProgramKind::Resolution,
            ValueType::Player,
            &[],
        ),
        action_program(
            ActionKind::ControlPlayerToPlayChosenHandCard,
            ProgramKind::Resolution,
            ValueType::Player,
            &[Capability::CandidateSelection, Capability::PlayerDecision],
        ),
    ];

    for program in programs {
        verify(&program, &NativeRegistry::default()).expect("typed ordered resolution action");
    }
    for (kind, suspension) in [
        (
            ActionKind::PartitionDefendersAndRestrictBlocks,
            ActionSuspension::TypedContinuation,
        ),
        (
            ActionKind::CreateRandomPileBlockDeclarationReplacement,
            ActionSuspension::Never,
        ),
        (
            ActionKind::ControlPlayerToPlayChosenHandCard,
            ActionSuspension::TypedContinuation,
        ),
    ] {
        assert_eq!(kind.contract().suspension, suspension);
        assert_eq!(ActionKind::from_tag(kind.tag()), Some(kind));
    }
    assert_eq!(
        [
            ActionKind::PartitionDefendersAndRestrictBlocks.tag(),
            ActionKind::CreateRandomPileBlockDeclarationReplacement.tag(),
            ActionKind::ControlPlayerToPlayChosenHandCard.tag(),
        ],
        [64, 65, 66]
    );
}

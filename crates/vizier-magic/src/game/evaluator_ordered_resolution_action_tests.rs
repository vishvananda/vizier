use std::collections::BTreeSet;

use vizier_core::PlayerId;
use vizier_rules::{
    ActionKind, CONTINUATION_VERSION, Capability, IR_VERSION, Operation, Program, ProgramKind,
    Register, RulesetBuilder, ValueType,
};

use super::tests::NoQueries;
use super::{CoreActionEffect, ProgramEffect, RuntimeValue, evaluate};

fn evaluate_action(
    kind: ActionKind,
    program_kind: ProgramKind,
    parameter: Register,
    input: RuntimeValue,
    dependencies: &[Capability],
) -> Vec<ProgramEffect> {
    let mut required_capabilities = dependencies.iter().copied().collect::<BTreeSet<_>>();
    required_capabilities.insert(Capability::CoreAction(kind));
    let program = Program {
        version: IR_VERSION,
        continuation_version: CONTINUATION_VERSION,
        kind: program_kind,
        parameters: vec![parameter],
        captures: Vec::new(),
        required_capabilities: required_capabilities.clone(),
        operations: vec![
            Operation::ApplyAction {
                kind,
                inputs: vec![parameter],
                continuation_slot: match kind.contract().suspension {
                    vizier_rules::ActionSuspension::Never => None,
                    vizier_rules::ActionSuspension::TypedContinuation
                    | vizier_rules::ActionSuspension::TypedContinuationWithCaptures(_) => Some(0),
                },
                item_bound: 16,
            },
            Operation::Return,
        ],
    };
    let mut builder = RulesetBuilder::default();
    for capability in required_capabilities {
        builder.provide_capability(capability);
    }
    evaluate(
        &NoQueries,
        &builder.freeze().expect("ordered action ruleset"),
        &program,
        vec![input],
    )
    .expect("ordered action evaluates")
}

#[test]
fn ordered_resolution_actions_preserve_typed_operands_and_bounds() {
    super::action::explore::tests::explore_preserves_the_exploring_object();
    let player = PlayerId(2);
    assert_eq!(
        evaluate_action(
            ActionKind::PartitionDefendersAndRestrictBlocks,
            ProgramKind::TriggerResolution,
            Register::new(0, ValueType::Player),
            RuntimeValue::Player(player),
            &[Capability::CandidateSelection, Capability::PlayerDecision],
        ),
        vec![ProgramEffect::PartitionDefendersAndRestrictBlocks]
    );
    assert_eq!(
        evaluate_action(
            ActionKind::CreateRandomPileBlockDeclarationReplacement,
            ProgramKind::Resolution,
            Register::new(0, ValueType::Player),
            RuntimeValue::Player(player),
            &[],
        ),
        vec![ProgramEffect::ReplaceBlockDeclarationWithRandomPiles { controller: player }]
    );
    assert_eq!(
        evaluate_action(
            ActionKind::ControlPlayerToPlayChosenHandCard,
            ProgramKind::Resolution,
            Register::new(0, ValueType::Player),
            RuntimeValue::Player(player),
            &[Capability::CandidateSelection, Capability::PlayerDecision],
        ),
        vec![ProgramEffect::ControlPlayerToPlayChosenHandCard { player }]
    );
    let player = Register::new(0, ValueType::Player);
    let library = Register::new(1, ValueType::Region);
    let exile = Register::new(2, ValueType::Region);
    let look = Register::new(3, ValueType::Int);
    let count = Register::new(4, ValueType::Int);
    let one = Register::new(5, ValueType::Int);
    let expiration = Register::new(6, ValueType::Duration);
    let program = Program {
        version: IR_VERSION,
        continuation_version: CONTINUATION_VERSION,
        kind: ProgramKind::Resolution,
        parameters: vec![player, library, exile, look, count],
        captures: Vec::new(),
        required_capabilities: BTreeSet::from([
            Capability::CandidateSelection,
            Capability::PlayerDecision,
            Capability::RegionQuery,
            Capability::ZoneMoveProposal,
            Capability::CoreAction(ActionKind::ExileTopForPlay),
            Capability::CoreAction(ActionKind::RandomlyExileTopCards),
            Capability::CoreAction(ActionKind::ReorderRegionTop),
        ]),
        operations: vec![
            Operation::ConstInt { out: one, value: 1 },
            Operation::ConstDuration {
                out: expiration,
                value: vizier_rules::DurationKind::UntilNextStep {
                    player: vizier_rules::DurationPlayer::EffectController,
                    step: vizier_rules::DurationStep::Upkeep,
                },
            },
            Operation::ApplyAction {
                kind: ActionKind::ExileTopForPlay,
                inputs: vec![player, one, expiration],
                continuation_slot: None,
                item_bound: 1,
            },
            Operation::ApplyAction {
                kind: ActionKind::RandomlyExileTopCards,
                inputs: vec![player, library, exile, look, count],
                continuation_slot: None,
                item_bound: 8,
            },
            Operation::ApplyAction {
                kind: ActionKind::ReorderRegionTop,
                inputs: vec![player, library, count],
                continuation_slot: Some(0),
                item_bound: 4,
            },
            Operation::Return,
        ],
    };
    let mut builder = vizier_rules::RulesetBuilder::default();
    for capability in &program.required_capabilities {
        builder.provide_capability(*capability);
    }
    let ruleset = builder.freeze().expect("library top exile ruleset");
    let player_id = PlayerId(2);
    let library_location = crate::state::ObjectLocation {
        region: crate::state::RegionId::from_index(7),
        container: None,
    };
    let exile_location = crate::state::ObjectLocation {
        region: crate::state::RegionId::from_index(8),
        container: None,
    };

    assert_eq!(
        evaluate(
            &NoQueries,
            &ruleset,
            &program,
            vec![
                RuntimeValue::Player(player_id),
                RuntimeValue::Region(library_location),
                RuntimeValue::Region(exile_location),
                RuntimeValue::Int(8),
                RuntimeValue::Int(4),
            ],
        ),
        Ok(vec![
            ProgramEffect::CoreAction(CoreActionEffect::ExileTopForPlay {
                count: 1,
                duration: vizier_rules::DurationKind::UntilNextStep {
                    player: vizier_rules::DurationPlayer::EffectController,
                    step: vizier_rules::DurationStep::Upkeep
                },
                player: player_id,
                maximum: 1,
            }),
            ProgramEffect::CoreAction(CoreActionEffect::RandomlyExileTopCards {
                player: player_id,
                source: library_location,
                destination: exile_location,
                look: 8,
                count: 4,
            }),
            ProgramEffect::CoreAction(CoreActionEffect::ReorderRegionTop {
                player: player_id,
                region: library_location,
                count: 4,
                destination: None,
            }),
        ])
    );
}

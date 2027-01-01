use crate::state::EvaluatedProposal;
use std::collections::BTreeSet;

use vizier_content_magic::{AbilityDefId, BasicLandType, TokenDefId};
use vizier_core::{ObjectId, PlayerId};
use vizier_rules::{
    ActionKind, CONTINUATION_VERSION, Capability, CaptureKind, CaptureSpec, DurationKind,
    IR_VERSION, IntegerComparison, IntegerDivisionRounding, IterationAuthority,
    MAXIMUM_BOUNDED_ITEMS, Operation, Program, ProgramKind, ProposalKind, QueryKind, RegionKind,
    Register, RulesetBuilder, ScheduleBoundaryKind, SelectorKind, ValueType,
};

use super::{
    EvaluationError, ProgramCapture, ProgramCaptureValue, ProgramEffect, RuntimeValue, TokenAttack,
    evaluate,
};
use crate::state::{ObjectLocation, ObjectReference, RegionId, TargetRef};

#[path = "evaluator_absent_player_tests.rs"]
mod absent_player_tests;
#[path = "evaluator_checked_add_tests.rs"]
mod checked_add_tests;
#[path = "evaluator_combat_tests.rs"]
mod combat_tests;
#[path = "evaluator_draw_zero_tests.rs"]
mod draw_zero_tests;
#[path = "evaluator_partial_region_tests.rs"]
mod partial_region_tests;
#[path = "evaluator_player_identity_tests.rs"]
mod player_identity_tests;
#[path = "evaluator_unknown_query_tests.rs"]
mod unknown_query_tests;

pub(super) use vizier_magic_evaluator::test_queries::{
    FixedStateQueries, NoQueries, OrderedPlayers,
};

struct OneLegalTarget;

impl super::RuntimeQueries for OneLegalTarget {
    fn target_is_legal(&self, target_spec: u32, target: &TargetRef) -> bool {
        target_spec == 2 && *target == TargetRef::Object(ObjectId::from_parts(14, 1))
    }
    fn object_controller(&self, _: &ObjectReference) -> Option<PlayerId> {
        None
    }
    fn object_owner(&self, _: &ObjectReference) -> Option<PlayerId> {
        None
    }
    fn target_owner(&self, _: &TargetRef) -> Option<PlayerId> {
        None
    }
    fn region(&self, _: RegionKind, _: Option<PlayerId>) -> Option<ObjectLocation> {
        None
    }
    fn players_of_the_game(&self) -> Option<Vec<PlayerId>> {
        Some(self.players_in_turn_order())
    }
    fn players_in_turn_order(&self) -> Vec<PlayerId> {
        vec![PlayerId(1), PlayerId(2)]
    }
    fn object_mana_value(&self, _: &ObjectReference) -> Option<i64> {
        None
    }
    fn object_toughness(&self, _: &ObjectReference) -> Option<i64> {
        None
    }
    fn object_chosen_basic_land_type(&self, _: &ObjectReference) -> Option<i64> {
        None
    }
    fn object_characteristic_count(&self, _: &ObjectReference, _: i64) -> Option<i64> {
        None
    }
    fn player_hand_size(&self, _: PlayerId) -> Option<i64> {
        None
    }
    fn player_life_total(&self, _: PlayerId) -> Option<i64> {
        None
    }
    fn controlled_basic_land_count(&self, _: PlayerId, _: BasicLandType) -> Option<i64> {
        None
    }
    fn player_damage_this_turn(&self, _: PlayerId) -> Option<i64> {
        None
    }
    fn object_counter_count(&self, _: &TargetRef, _: i64) -> Option<i64> {
        None
    }
    fn creatures_died_this_turn(&self) -> Option<i64> {
        None
    }
    fn target_controller(&self, _: &TargetRef) -> Option<PlayerId> {
        None
    }
    fn target_power(&self, _: &TargetRef) -> Option<i64> {
        None
    }
}

pub(super) fn life_change(player: Register, amount: Register) -> Operation {
    Operation::ProposeEvent {
        kind: ProposalKind::LifeChange,
        inputs: vec![player, amount],
    }
}

fn create_token_program(count: i64) -> Program {
    let definition = Register::new(0, ValueType::Definition);
    let controller = Register::new(1, ValueType::Player);
    let count_register = Register::new(2, ValueType::Int);
    Program {
        version: IR_VERSION,
        continuation_version: CONTINUATION_VERSION,
        kind: ProgramKind::Resolution,
        parameters: vec![definition, controller],
        captures: Vec::new(),
        required_capabilities: BTreeSet::from([Capability::CreateTokenProposal]),
        operations: vec![
            Operation::ConstInt {
                out: count_register,
                value: count,
            },
            Operation::ProposeEvent {
                kind: ProposalKind::CreateToken,
                inputs: vec![definition, controller, count_register],
            },
            Operation::Return,
        ],
    }
}

#[test]
fn token_proposals_preserve_definition_controller_and_bounds() {
    super::action::attacking_tokens::tests::operands_preserve_batch_and_reject_invalid_counts();
    crate::game::living_weapon::tests::creation_attaches_before_state_based_actions_and_uses_trigger_controller();
    crate::game::living_weapon::tests::missing_battlefield_source_does_not_cancel_creation();
    super::action_populate_tests::populate_preserves_controller_and_repetitions_and_rejects_negative_count();
    super::action::token_creation::tests::attached_token_preserves_definition_destination_and_controller();
    super::action::incubate::tests::creation_preserves_definition_controller_and_zero_or_positive_counters();
    let mut ruleset = RulesetBuilder::default();
    ruleset.provide_capability(Capability::CreateTokenProposal);
    let ruleset = ruleset.freeze().expect("ruleset");
    let token = TokenDefId::from_index(7);
    let controller = PlayerId(2);
    let parameters = || {
        vec![
            RuntimeValue::TokenDefinition(token),
            RuntimeValue::Player(controller),
        ]
    };

    assert_eq!(
        evaluate(&NoQueries, &ruleset, &create_token_program(3), parameters(),),
        Ok(vec![ProgramEffect::CreateToken {
            definition: token,
            creation_colors: None,
            creation_x: None,
            creation_toughness: None,
            controller,
            count: 3,
            attacking: TokenAttack::Not,
            tapped: false,
        }])
    );

    // CR 107.1b: a negative number used to determine an effect creates zero.
    for count in [0, -1, i64::MIN] {
        assert_eq!(
            evaluate(
                &NoQueries,
                &ruleset,
                &create_token_program(count),
                parameters()
            ),
            Ok(vec![ProgramEffect::CreateToken {
                definition: token,
                creation_colors: None,
                creation_x: None,
                creation_toughness: None,
                controller,
                count: 0,
                attacking: TokenAttack::Not,
                tapped: false,
            }])
        );
    }

    let over_limit = i64::from(u16::MAX) + 1;
    assert_eq!(
        evaluate(
            &NoQueries,
            &ruleset,
            &create_token_program(over_limit),
            parameters(),
        ),
        Err(EvaluationError::InvalidTokenCount(over_limit))
    );
}

#[test]
fn search_and_shuffle_actions_preserve_explicit_regions_and_player() {
    let player_register = Register::new(0, ValueType::Player);
    let source_register = Register::new(1, ValueType::Region);
    let destination_register = Register::new(2, ValueType::Region);
    let count_register = Register::new(3, ValueType::Int);
    let program = Program {
        version: IR_VERSION,
        continuation_version: CONTINUATION_VERSION,
        kind: ProgramKind::Resolution,
        parameters: vec![
            player_register,
            source_register,
            destination_register,
            count_register,
        ],
        captures: Vec::new(),
        required_capabilities: BTreeSet::from([
            Capability::CandidateSelection,
            Capability::PlayerDecision,
            Capability::CoreAction(ActionKind::SearchRegion),
            Capability::CoreAction(ActionKind::ShuffleLibrary),
        ]),
        operations: vec![
            Operation::ApplyAction {
                kind: ActionKind::SearchRegion,
                inputs: vec![
                    player_register,
                    player_register,
                    source_register,
                    destination_register,
                    count_register,
                ],
                continuation_slot: Some(0),
                item_bound: MAXIMUM_BOUNDED_ITEMS,
            },
            Operation::ApplyAction {
                kind: ActionKind::ShuffleLibrary,
                inputs: vec![player_register],
                continuation_slot: None,
                item_bound: MAXIMUM_BOUNDED_ITEMS,
            },
            Operation::Return,
        ],
    };
    let mut builder = RulesetBuilder::default();
    for capability in &program.required_capabilities {
        builder.provide_capability(*capability);
    }
    let ruleset = builder.freeze().expect("ruleset");
    ruleset.verify(&program).expect("search program");
    let player = PlayerId(2);
    let source = ObjectLocation {
        region: RegionId::from_index(3),
        container: None,
    };
    let destination = ObjectLocation {
        region: RegionId::from_index(4),
        container: None,
    };

    assert_eq!(
        evaluate(
            &NoQueries,
            &ruleset,
            &program,
            vec![
                RuntimeValue::Player(player),
                RuntimeValue::Region(source),
                RuntimeValue::Region(destination),
                RuntimeValue::Int(1),
            ],
        ),
        Ok(vec![
            ProgramEffect::CoreAction(super::CoreActionEffect::SearchRegion {
                library_owner: player,
                decision_player: player,
                source,
                destination,
                count: 1,
            }),
            ProgramEffect::CoreAction(super::CoreActionEffect::ShuffleLibrary(
                crate::state::LibraryShuffle::whole(player)
            )),
        ])
    );
}

#[test]
fn sacrifice_action_preserves_its_resolved_object_target() {
    let target_register = Register::new(0, ValueType::Target);
    let program = Program {
        version: IR_VERSION,
        continuation_version: CONTINUATION_VERSION,
        kind: ProgramKind::TriggerResolution,
        parameters: vec![target_register],
        captures: Vec::new(),
        required_capabilities: BTreeSet::from([Capability::CoreAction(
            ActionKind::SacrificeObject,
        )]),
        operations: vec![
            Operation::ApplyAction {
                kind: ActionKind::SacrificeObject,
                inputs: vec![target_register],
                continuation_slot: None,
                item_bound: 1,
            },
            Operation::Return,
        ],
    };
    let mut builder = RulesetBuilder::default();
    builder.provide_capability(Capability::CoreAction(ActionKind::SacrificeObject));
    let ruleset = builder.freeze().expect("ruleset");
    let target = TargetRef::Object(ObjectId::from_parts(20, 1));

    assert_eq!(
        evaluate(
            &NoQueries,
            &ruleset,
            &program,
            vec![RuntimeValue::Target(target.clone())],
        ),
        Ok(vec![ProgramEffect::CoreAction(
            super::CoreActionEffect::SacrificeObject { target }
        )])
    );
}

#[test]
fn region_reorder_actions_preserve_chooser_region_count_and_library_owner() {
    super::action::manifest::tests::manifest_action_preserves_selected_cards_and_controller();
    let chooser_register = Register::new(0, ValueType::Player);
    let owner_register = Register::new(1, ValueType::Player);
    let region_register = Register::new(2, ValueType::Region);
    let count_register = Register::new(3, ValueType::Int);
    let program = Program {
        version: IR_VERSION,
        continuation_version: CONTINUATION_VERSION,
        kind: ProgramKind::Resolution,
        parameters: vec![chooser_register, owner_register, region_register],
        captures: Vec::new(),
        required_capabilities: BTreeSet::from([
            Capability::CandidateSelection,
            Capability::PlayerDecision,
            Capability::RegionQuery,
            Capability::CoreAction(ActionKind::ReorderRegionTop),
            Capability::CoreAction(ActionKind::MayShuffleLibrary),
        ]),
        operations: vec![
            Operation::ConstInt {
                out: count_register,
                value: 3,
            },
            Operation::ApplyAction {
                kind: ActionKind::ReorderRegionTop,
                inputs: vec![chooser_register, region_register, count_register],
                continuation_slot: Some(0),
                item_bound: 3,
            },
            Operation::ApplyAction {
                kind: ActionKind::MayShuffleLibrary,
                inputs: vec![chooser_register, owner_register],
                continuation_slot: Some(1),
                item_bound: 1,
            },
            Operation::Return,
        ],
    };
    let mut builder = RulesetBuilder::default();
    for capability in &program.required_capabilities {
        builder.provide_capability(*capability);
    }
    let ruleset = builder.freeze().expect("ruleset");
    let chooser = PlayerId(1);
    let owner = PlayerId(2);
    let region = ObjectLocation {
        region: RegionId::from_index(7),
        container: None,
    };

    assert_eq!(
        evaluate(
            &NoQueries,
            &ruleset,
            &program,
            vec![
                RuntimeValue::Player(chooser),
                RuntimeValue::Player(owner),
                RuntimeValue::Region(region),
            ],
        ),
        Ok(vec![
            ProgramEffect::CoreAction(super::CoreActionEffect::ReorderRegionTop {
                player: chooser,
                region,
                count: 3,
                destination: None,
            }),
            ProgramEffect::CoreAction(super::CoreActionEffect::MayShuffleLibrary {
                player: chooser,
                library_owner: owner,
            }),
        ])
    );
}

#[test]
fn optional_draw_action_preserves_explicit_player_and_count() {
    super::action::assert_blight_contract();
    draw_zero_tests::zero_draw_is_event_free_and_preserves_following_effects();
    let player_register = Register::new(0, ValueType::Player);
    let count_register = Register::new(1, ValueType::Int);
    let program = Program {
        version: IR_VERSION,
        continuation_version: CONTINUATION_VERSION,
        kind: ProgramKind::TriggerResolution,
        parameters: vec![player_register],
        captures: Vec::new(),
        required_capabilities: BTreeSet::from([
            Capability::PlayerDecision,
            Capability::CoreAction(ActionKind::MayDrawCards),
        ]),
        operations: vec![
            Operation::ConstInt {
                out: count_register,
                value: 2,
            },
            Operation::ApplyAction {
                kind: ActionKind::MayDrawCards,
                inputs: vec![player_register, count_register],
                continuation_slot: Some(0),
                item_bound: 2,
            },
            Operation::Return,
        ],
    };
    let mut builder = RulesetBuilder::default();
    for capability in &program.required_capabilities {
        builder.provide_capability(*capability);
    }
    let ruleset = builder.freeze().expect("ruleset");
    let player = PlayerId(3);

    assert_eq!(
        evaluate(
            &NoQueries,
            &ruleset,
            &program,
            vec![RuntimeValue::Player(player)],
        ),
        Ok(vec![ProgramEffect::Proposal(EvaluatedProposal::Draw {
            player,
            count: 2
        })])
    );
}

#[test]
fn player_iteration_preserves_selection_order_and_runtime_bounds() {
    let players = Register::new(0, ValueType::PlayerSet);
    let player = Register::new(1, ValueType::Player);
    let count = Register::new(2, ValueType::Int);
    let program = Program {
        version: IR_VERSION,
        continuation_version: CONTINUATION_VERSION,
        kind: ProgramKind::Resolution,
        parameters: Vec::new(),
        captures: Vec::new(),
        required_capabilities: BTreeSet::from([
            Capability::CandidateSelection,
            Capability::DrawProposal,
            Capability::CoreAction(ActionKind::DiscardHands),
        ]),
        operations: vec![
            Operation::Select {
                out: players,
                selector: SelectorKind::PlayersInTurnOrder,
                inputs: Vec::new(),
                maximum: 2,
            },
            Operation::ConstInt {
                out: count,
                value: 7,
            },
            Operation::ApplyAction {
                kind: ActionKind::DiscardHands,
                inputs: vec![players],
                continuation_slot: None,
                item_bound: 2,
            },
            Operation::ForEach {
                collection: players,
                item: player,
                maximum: 2,
                authority: IterationAuthority::FiniteCollection,
                operations: vec![Operation::ProposeEvent {
                    kind: ProposalKind::Draw,
                    inputs: vec![player, count],
                }],
            },
            Operation::Return,
        ],
    };
    let mut builder = RulesetBuilder::default();
    for capability in &program.required_capabilities {
        builder.provide_capability(*capability);
    }
    let ruleset = builder.freeze().expect("ruleset");
    ruleset.verify(&program).expect("player iteration program");
    let selected = vec![PlayerId(2), PlayerId(1)];

    assert_eq!(
        evaluate(
            &OrderedPlayers(selected.clone()),
            &ruleset,
            &program,
            Vec::new(),
        ),
        Ok(vec![
            ProgramEffect::CoreAction(super::CoreActionEffect::DiscardHands {
                players: selected,
                restock_bonus: None
            }),
            ProgramEffect::Proposal(EvaluatedProposal::Draw {
                player: PlayerId(2),
                count: 7,
            }),
            ProgramEffect::Proposal(EvaluatedProposal::Draw {
                player: PlayerId(1),
                count: 7,
            }),
        ])
    );
    assert_eq!(
        evaluate(
            &OrderedPlayers(vec![PlayerId(1), PlayerId(2), PlayerId(3)]),
            &ruleset,
            &program,
            Vec::new(),
        ),
        Err(EvaluationError::SelectionBoundExceeded {
            actual: 3,
            maximum: 2,
        })
    );
}

#[test]
fn player_set_library_reset_action_preserves_selection_order() {
    let players = Register::new(0, ValueType::PlayerSet);
    let mode = Register::new(1, ValueType::Int);
    let transfer = vizier_rules::HandLibraryTransfer::HandAndGraveyard;
    let program = Program {
        version: IR_VERSION,
        continuation_version: CONTINUATION_VERSION,
        kind: ProgramKind::Resolution,
        parameters: Vec::new(),
        captures: Vec::new(),
        required_capabilities: BTreeSet::from([
            Capability::CandidateSelection,
            Capability::DrawProposal,
            Capability::ZoneMoveProposal,
            Capability::CoreAction(ActionKind::MoveHandsToLibraries),
        ]),
        operations: vec![
            Operation::Select {
                out: players,
                selector: SelectorKind::PlayersInTurnOrder,
                inputs: Vec::new(),
                maximum: 2,
            },
            Operation::ConstInt {
                out: mode,
                value: i64::from(transfer.tag()),
            },
            Operation::ApplyAction {
                kind: ActionKind::MoveHandsToLibraries,
                inputs: vec![players, mode],
                continuation_slot: None,
                item_bound: 2,
            },
            Operation::Return,
        ],
    };
    let mut builder = RulesetBuilder::default();
    for capability in &program.required_capabilities {
        builder.provide_capability(*capability);
    }
    let ruleset = builder.freeze().expect("ruleset");
    let selected = vec![PlayerId(2), PlayerId(1)];

    assert_eq!(
        evaluate(
            &OrderedPlayers(selected.clone()),
            &ruleset,
            &program,
            Vec::new(),
        ),
        Ok(vec![ProgramEffect::CoreAction(
            super::CoreActionEffect::MoveHandsToLibraries {
                players: selected,
                mode: transfer,
                maximum: 2
            }
        )])
    );
}

#[test]
fn state_queries_emit_the_runtime_values_and_reject_ambiguous_land_masks() {
    super::selection_attached_lki_tests::attached_type_selection_uses_the_sacrificed_aura_last_known_attachment();
    super::selection::shared_type_tests::selects_the_attached_creature_and_creatures_sharing_its_type();
    super::selection::shared_type_tests::fails_when_the_attachment_relation_cannot_be_queried();
    assert_object_owner_and_player_life_queries();

    let object = Register::new(0, ValueType::Object);
    let player = Register::new(1, ValueType::Player);
    let target = Register::new(2, ValueType::Target);
    let land_type = Register::new(3, ValueType::Int);
    let values = [
        Register::new(4, ValueType::Int),
        Register::new(5, ValueType::Int),
        Register::new(6, ValueType::Int),
        Register::new(7, ValueType::Int),
        Register::new(8, ValueType::Int),
        Register::new(9, ValueType::Int),
        Register::new(10, ValueType::Int),
    ];
    let target_controller = Register::new(11, ValueType::Player);
    let target_power = Register::new(12, ValueType::Int);
    let chosen_land_type = Register::new(13, ValueType::Int);
    let characteristic_count = Register::new(14, ValueType::Int);
    let count_selector = Register::new(15, ValueType::Int);
    let target_mana_value = Register::new(16, ValueType::Int);
    let mut program = Program {
        version: IR_VERSION,
        continuation_version: CONTINUATION_VERSION,
        kind: ProgramKind::Resolution,
        parameters: vec![object, player, target],
        captures: Vec::new(),
        required_capabilities: BTreeSet::from([
            Capability::StateQuery,
            Capability::LifeChangeProposal,
        ]),
        operations: vec![
            Operation::ConstInt {
                out: land_type,
                value: i64::from(BasicLandType::Swamp.runtime_bit()),
            },
            Operation::ConstInt {
                out: count_selector,
                value: 1,
            },
            Operation::Query {
                out: values[0],
                kind: QueryKind::ObjectManaValue,
                inputs: vec![object],
            },
            Operation::Query {
                out: values[1],
                kind: QueryKind::ObjectToughness,
                inputs: vec![object],
            },
            Operation::Query {
                out: values[2],
                kind: QueryKind::PlayerHandSize,
                inputs: vec![player],
            },
            Operation::Query {
                out: values[3],
                kind: QueryKind::ControlledBasicLandCount,
                inputs: vec![player, land_type],
            },
            Operation::Query {
                out: values[4],
                kind: QueryKind::PlayerDamageThisTurn,
                inputs: vec![player],
            },
            Operation::Query {
                out: values[5],
                kind: QueryKind::ObjectCounterCount,
                inputs: vec![target, land_type],
            },
            Operation::Query {
                out: values[6],
                kind: QueryKind::CreaturesDiedThisTurn,
                inputs: Vec::new(),
            },
            Operation::Query {
                out: target_controller,
                kind: QueryKind::TargetController,
                inputs: vec![target],
            },
            Operation::Query {
                out: target_power,
                kind: QueryKind::TargetPower,
                inputs: vec![target],
            },
            Operation::Query {
                out: target_mana_value,
                kind: QueryKind::TargetManaValue,
                inputs: vec![target],
            },
            Operation::Query {
                out: chosen_land_type,
                kind: QueryKind::ObjectChosenBasicLandType,
                inputs: vec![object],
            },
            Operation::Query {
                out: characteristic_count,
                kind: QueryKind::ObjectCharacteristicCount,
                inputs: vec![object, count_selector],
            },
            life_change(player, values[0]),
            life_change(player, values[1]),
            life_change(player, values[2]),
            life_change(player, values[3]),
            life_change(player, values[4]),
            life_change(player, values[5]),
            life_change(player, values[6]),
            life_change(player, chosen_land_type),
            life_change(player, characteristic_count),
            life_change(player, target_mana_value),
            life_change(target_controller, target_power),
            Operation::Return,
        ],
    };
    let mut builder = RulesetBuilder::default();
    for capability in &program.required_capabilities {
        builder.provide_capability(*capability);
    }
    let ruleset = builder.freeze().expect("ruleset");
    let player_id = PlayerId(3);
    let object_id = ObjectReference::Live(ObjectId::from_parts(12, 1));

    assert_eq!(
        evaluate(
            &FixedStateQueries,
            &ruleset,
            &program,
            vec![
                RuntimeValue::Object(object_id.clone()),
                RuntimeValue::Player(player_id),
                RuntimeValue::Target(TargetRef::Object(ObjectId::from_parts(13, 1)))
            ],
        ),
        Ok((4..=10)
            .map(|amount| ProgramEffect::LifeChange {
                player: player_id,
                amount,
            })
            .chain([ProgramEffect::LifeChange {
                player: player_id,
                amount: i64::from(BasicLandType::Swamp.runtime_bit()),
            }])
            .chain([ProgramEffect::LifeChange {
                player: player_id,
                amount: 12,
            }])
            .chain([ProgramEffect::LifeChange {
                player: player_id,
                amount: 4,
            }])
            .chain([ProgramEffect::LifeChange {
                player: PlayerId(4),
                amount: 11,
            }])
            .collect())
    );

    let invalid_mask =
        i64::from(BasicLandType::Swamp.runtime_bit() | BasicLandType::Forest.runtime_bit());
    let Operation::ConstInt { value, .. } = &mut program.operations[0] else {
        unreachable!()
    };
    *value = invalid_mask;
    assert_eq!(
        evaluate(
            &FixedStateQueries,
            &ruleset,
            &program,
            vec![
                RuntimeValue::Object(object_id),
                RuntimeValue::Player(player_id),
                RuntimeValue::Target(TargetRef::Object(ObjectId::from_parts(13, 1)))
            ],
        ),
        Err(EvaluationError::InvalidBasicLandTypeMask(invalid_mask))
    );
}

#[test]
fn zero_resource_action_has_no_effect() {
    let resource_player = Register::new(0, ValueType::Player);
    let resource = Register::new(1, ValueType::Int);
    let amount = Register::new(2, ValueType::Int);
    let zero_resource_program = Program {
        version: IR_VERSION,
        continuation_version: CONTINUATION_VERSION,
        kind: ProgramKind::Resolution,
        parameters: vec![resource_player, resource, amount],
        captures: Vec::new(),
        required_capabilities: BTreeSet::from([Capability::CoreAction(ActionKind::AddResource)]),
        operations: vec![
            Operation::ApplyAction {
                kind: ActionKind::AddResource,
                inputs: vec![resource_player, resource, amount],
                continuation_slot: None,
                item_bound: 1,
            },
            Operation::Return,
        ],
    };
    let mut builder = RulesetBuilder::default();
    builder.provide_capability(Capability::CoreAction(ActionKind::AddResource));
    let ruleset = builder.freeze().expect("resource ruleset");
    let player_id = PlayerId(3);
    assert_eq!(
        evaluate(
            &NoQueries,
            &ruleset,
            &zero_resource_program,
            vec![
                RuntimeValue::Player(player_id),
                RuntimeValue::Int(2),
                RuntimeValue::Int(0),
            ],
        ),
        Ok(Vec::new())
    );
}

fn assert_object_owner_and_player_life_queries() {
    let object = Register::new(0, ValueType::Object);
    let owner = Register::new(1, ValueType::Player);
    let life_total = Register::new(2, ValueType::Int);
    let program = Program {
        version: IR_VERSION,
        continuation_version: CONTINUATION_VERSION,
        kind: ProgramKind::Resolution,
        parameters: vec![object],
        captures: Vec::new(),
        required_capabilities: BTreeSet::from([
            Capability::OwnerQuery,
            Capability::StateQuery,
            Capability::LifeChangeProposal,
        ]),
        operations: vec![
            Operation::Query {
                out: owner,
                kind: QueryKind::ObjectOwner,
                inputs: vec![object],
            },
            Operation::Query {
                out: life_total,
                kind: QueryKind::PlayerLifeTotal,
                inputs: vec![owner],
            },
            life_change(owner, life_total),
            Operation::Return,
        ],
    };
    let mut builder = RulesetBuilder::default();
    for capability in &program.required_capabilities {
        builder.provide_capability(*capability);
    }
    let ruleset = builder.freeze().expect("ruleset");

    assert_eq!(
        evaluate(
            &FixedStateQueries,
            &ruleset,
            &program,
            vec![RuntimeValue::Object(ObjectReference::Live(
                ObjectId::from_parts(12, 1),
            ))],
        ),
        Ok(vec![ProgramEffect::LifeChange {
            player: PlayerId(5),
            amount: 13,
        }])
    );
}

#[test]
fn invalid_target_state_propagates_through_integer_arithmetic() {
    let target = Register::new(0, ValueType::Target);
    let player = Register::new(1, ValueType::Player);
    let power = Register::new(2, ValueType::Int);
    let zero = Register::new(3, ValueType::Int);
    let amount = Register::new(4, ValueType::Int);
    let program = Program {
        version: IR_VERSION,
        continuation_version: CONTINUATION_VERSION,
        kind: ProgramKind::Resolution,
        parameters: vec![target, player],
        captures: Vec::new(),
        required_capabilities: BTreeSet::from([
            Capability::TargetValidation,
            Capability::StateQuery,
            Capability::LifeChangeProposal,
        ]),
        operations: vec![
            Operation::ValidateTarget {
                target,
                target_spec: 1,
            },
            Operation::Query {
                out: power,
                kind: QueryKind::TargetPower,
                inputs: vec![target],
            },
            Operation::ConstInt {
                out: zero,
                value: 0,
            },
            Operation::CheckedSubtractFloorZero {
                out: amount,
                left: power,
                right: zero,
            },
            Operation::ProposeEvent {
                kind: ProposalKind::LifeChange,
                inputs: vec![player, amount],
            },
            Operation::Return,
        ],
    };
    let mut builder = RulesetBuilder::default();
    for capability in &program.required_capabilities {
        builder.provide_capability(*capability);
    }
    let ruleset = builder.freeze().expect("ruleset");

    assert_eq!(
        evaluate(
            &NoQueries,
            &ruleset,
            &program,
            vec![
                RuntimeValue::Target(TargetRef::Object(ObjectId::from_parts(13, 1))),
                RuntimeValue::Player(PlayerId(3)),
            ],
        ),
        Ok(Vec::new())
    );

    let player = Register::new(0, ValueType::Player);
    let dividend = Register::new(1, ValueType::Int);
    let divisor = Register::new(2, ValueType::Int);
    let threshold = Register::new(3, ValueType::Int);
    let floor = Register::new(4, ValueType::Int);
    let ceiling = Register::new(5, ValueType::Int);
    let above_threshold = Register::new(6, ValueType::Bool);
    let negated_ceiling = Register::new(7, ValueType::Int);
    let arithmetic = Program {
        version: IR_VERSION,
        continuation_version: CONTINUATION_VERSION,
        kind: ProgramKind::Resolution,
        parameters: vec![player, dividend, divisor, threshold],
        captures: Vec::new(),
        required_capabilities: BTreeSet::from([Capability::LifeChangeProposal]),
        operations: vec![
            Operation::CheckedDivide {
                out: floor,
                dividend,
                divisor,
                rounding: IntegerDivisionRounding::Floor,
            },
            Operation::CheckedDivide {
                out: ceiling,
                dividend,
                divisor,
                rounding: IntegerDivisionRounding::Ceiling,
            },
            Operation::CheckedNegate {
                out: negated_ceiling,
                input: ceiling,
            },
            Operation::CompareInt {
                out: above_threshold,
                left: floor,
                right: threshold,
                comparison: IntegerComparison::GreaterThan,
            },
            Operation::If {
                condition: above_threshold,
                then_operations: vec![life_change(player, negated_ceiling)],
                else_operations: vec![life_change(player, floor)],
            },
            Operation::Return,
        ],
    };
    let mut builder = RulesetBuilder::default();
    builder.provide_capability(Capability::LifeChangeProposal);
    let ruleset = builder.freeze().expect("arithmetic ruleset");
    let evaluate_arithmetic = |dividend, divisor, threshold| {
        evaluate(
            &NoQueries,
            &ruleset,
            &arithmetic,
            vec![
                RuntimeValue::Player(PlayerId(3)),
                RuntimeValue::Int(dividend),
                RuntimeValue::Int(divisor),
                RuntimeValue::Int(threshold),
            ],
        )
    };
    assert_eq!(
        evaluate_arithmetic(5, 2, 1),
        Ok(vec![ProgramEffect::LifeChange {
            player: PlayerId(3),
            amount: -3,
        }])
    );
    assert_eq!(
        evaluate_arithmetic(-5, 2, -4),
        Ok(vec![ProgramEffect::LifeChange {
            player: PlayerId(3),
            amount: 2,
        }])
    );
    assert_eq!(
        evaluate_arithmetic(5, 0, 1),
        Err(EvaluationError::DivisionByZero)
    );
    assert_eq!(
        evaluate_arithmetic(i64::MIN, 1, 0),
        Err(EvaluationError::IntegerOverflow)
    );
}

#[test]
fn continuous_effect_actions_preserve_duration_and_captures() {
    crate::game::undying_tests::sacrifice_returns_once_and_preserves_last_known_counter_condition();
    crate::game::earthbend::tests::earthbend_runtime_layers_persist_and_return_tracks_only_one_incarnation();
    let ability_register = Register::new(0, ValueType::Ability);
    let target_register = Register::new(1, ValueType::Target);
    let amount_register = Register::new(2, ValueType::Int);
    let object_register = Register::new(3, ValueType::Object);
    let duration_register = Register::new(4, ValueType::Duration);
    let program = Program {
        version: IR_VERSION,
        continuation_version: CONTINUATION_VERSION,
        kind: ProgramKind::Resolution,
        parameters: vec![
            ability_register,
            target_register,
            amount_register,
            object_register,
        ],
        captures: vec![
            CaptureSpec {
                tag: 3,
                kind: CaptureKind::LockedTarget,
                value_type: ValueType::Target,
            },
            CaptureSpec {
                tag: 5,
                kind: CaptureKind::ChosenValue,
                value_type: ValueType::Int,
            },
            CaptureSpec {
                tag: 7,
                kind: CaptureKind::SourceAtCreation,
                value_type: ValueType::Object,
            },
        ],
        required_capabilities: BTreeSet::from([Capability::CoreAction(
            ActionKind::CreateContinuousEffect,
        )]),
        operations: vec![
            Operation::Capture {
                capture_tag: 3,
                value: target_register,
            },
            Operation::Capture {
                capture_tag: 5,
                value: amount_register,
            },
            Operation::Capture {
                capture_tag: 7,
                value: object_register,
            },
            Operation::ConstDuration {
                out: duration_register,
                value: DurationKind::UntilEndOfCombat,
            },
            Operation::ApplyAction {
                kind: ActionKind::CreateContinuousEffect,
                inputs: vec![ability_register, duration_register],
                continuation_slot: None,
                item_bound: 1,
            },
            Operation::Return,
        ],
    };
    let mut ruleset = RulesetBuilder::default();
    ruleset.provide_capability(Capability::CoreAction(ActionKind::CreateContinuousEffect));
    let ruleset = ruleset.freeze().expect("ruleset");
    let ability = AbilityDefId::from_index(7);
    let target = TargetRef::Object(ObjectId::from_parts(11, 1));
    let source = ObjectReference::Live(ObjectId::from_parts(12, 1));

    assert!(ruleset.verify(&program).is_ok());
    assert_eq!(
        evaluate(
            &NoQueries,
            &ruleset,
            &program,
            vec![
                RuntimeValue::Ability(ability),
                RuntimeValue::Target(target.clone()),
                RuntimeValue::Int(4),
                RuntimeValue::Object(source.clone()),
            ],
        ),
        Ok(vec![ProgramEffect::CreateContinuousEffect {
            resolution: None,
            ability,
            duration: DurationKind::UntilEndOfCombat,
            captures: vec![
                ProgramCapture {
                    tag: 3,
                    value: ProgramCaptureValue::Target(target),
                },
                ProgramCapture {
                    tag: 5,
                    value: ProgramCaptureValue::Int(4),
                },
                ProgramCapture {
                    tag: 7,
                    value: ProgramCaptureValue::Object(source),
                },
            ],
        }])
    );
    let second_target_register = Register::new(5, ValueType::Target);
    let mut repeated = program.clone();
    repeated.parameters.push(second_target_register);
    repeated
        .required_capabilities
        .insert(Capability::TargetValidation);
    repeated.operations.insert(
        0,
        Operation::ValidateTarget {
            target: target_register,
            target_spec: 1,
        },
    );
    repeated.operations.pop();
    repeated.operations.extend([
        Operation::ValidateTarget {
            target: second_target_register,
            target_spec: 2,
        },
        Operation::Capture {
            capture_tag: 3,
            value: second_target_register,
        },
        Operation::ApplyAction {
            kind: ActionKind::CreateContinuousEffect,
            inputs: vec![ability_register, duration_register],
            continuation_slot: None,
            item_bound: 1,
        },
        Operation::Return,
    ]);
    let mut builder = RulesetBuilder::default();
    for capability in &repeated.required_capabilities {
        builder.provide_capability(*capability);
    }
    let ruleset = builder.freeze().expect("ruleset");
    let second_target = TargetRef::Object(ObjectId::from_parts(14, 1));
    assert!(ruleset.verify(&repeated).is_ok());
    assert_eq!(
        evaluate(
            &OneLegalTarget,
            &ruleset,
            &repeated,
            vec![
                RuntimeValue::Ability(ability),
                RuntimeValue::Target(TargetRef::Object(ObjectId::from_parts(11, 1))),
                RuntimeValue::Int(4),
                RuntimeValue::Object(ObjectReference::Live(ObjectId::from_parts(12, 1))),
                RuntimeValue::Target(second_target.clone()),
            ],
        ),
        Ok(vec![ProgramEffect::CreateContinuousEffect {
            resolution: None,
            ability,
            duration: DurationKind::UntilEndOfCombat,
            captures: vec![
                ProgramCapture {
                    tag: 3,
                    value: ProgramCaptureValue::Target(second_target),
                },
                ProgramCapture {
                    tag: 5,
                    value: ProgramCaptureValue::Int(4),
                },
                ProgramCapture {
                    tag: 7,
                    value: ProgramCaptureValue::Object(ObjectReference::Live(
                        ObjectId::from_parts(12, 1),
                    )),
                },
            ],
        }])
    );
}

#[test]
fn schedule_actions_preserve_linked_ability_boundary_and_capture() {
    let object_register = Register::new(0, ValueType::Object);
    let ability_register = Register::new(1, ValueType::Ability);
    let boundary_register = Register::new(2, ValueType::ScheduleBoundary);
    let program = Program {
        version: IR_VERSION,
        continuation_version: CONTINUATION_VERSION,
        kind: ProgramKind::TriggerResolution,
        parameters: vec![object_register, ability_register],
        captures: vec![CaptureSpec {
            tag: 0,
            kind: CaptureKind::LockedTarget,
            value_type: ValueType::Object,
        }],
        required_capabilities: BTreeSet::from([Capability::CoreAction(
            ActionKind::ScheduleProgram,
        )]),
        operations: vec![
            Operation::Capture {
                capture_tag: 0,
                value: object_register,
            },
            Operation::ConstScheduleBoundary {
                out: boundary_register,
                value: ScheduleBoundaryKind::any(vizier_rules::ScheduleStep::EndOfCombat),
            },
            Operation::ApplyAction {
                kind: ActionKind::ScheduleProgram,
                inputs: vec![ability_register, boundary_register],
                continuation_slot: None,
                item_bound: 1,
            },
            Operation::Return,
        ],
    };
    let mut ruleset = RulesetBuilder::default();
    ruleset.provide_capability(Capability::CoreAction(ActionKind::ScheduleProgram));
    let ruleset = ruleset.freeze().expect("ruleset");
    let ability = AbilityDefId::from_index(7);
    let object = ObjectReference::Live(ObjectId::from_parts(12, 1));

    assert_eq!(
        evaluate(
            &NoQueries,
            &ruleset,
            &program,
            vec![
                RuntimeValue::Object(object.clone()),
                RuntimeValue::Ability(ability),
            ],
        ),
        Ok(vec![ProgramEffect::ScheduleProgram {
            second: false,
            ability,
            boundary: ScheduleBoundaryKind::any(vizier_rules::ScheduleStep::EndOfCombat),
            captures: vec![ProgramCapture {
                tag: 0,
                value: ProgramCaptureValue::Object(object),
            }],
        }])
    );
}

#[test]
fn prevention_shield_actions_address_players_and_live_objects() {
    let player = Register::new(0, ValueType::Player);
    let object = Register::new(1, ValueType::Object);
    let player_target = Register::new(2, ValueType::Target);
    let object_target = Register::new(3, ValueType::Target);
    let amount = Register::new(4, ValueType::Int);
    let program = Program {
        version: IR_VERSION,
        continuation_version: CONTINUATION_VERSION,
        kind: ProgramKind::Resolution,
        parameters: vec![player, object],
        captures: Vec::new(),
        required_capabilities: BTreeSet::from([Capability::CoreAction(
            ActionKind::CreatePreventionShield,
        )]),
        operations: vec![
            Operation::AsTarget {
                out: player_target,
                input: player,
            },
            Operation::AsTarget {
                out: object_target,
                input: object,
            },
            Operation::ConstInt {
                out: amount,
                value: 3,
            },
            Operation::ApplyAction {
                kind: ActionKind::CreatePreventionShield,
                inputs: vec![player_target, amount],
                continuation_slot: None,
                item_bound: 1,
            },
            Operation::ApplyAction {
                kind: ActionKind::CreatePreventionShield,
                inputs: vec![object_target, amount],
                continuation_slot: None,
                item_bound: 1,
            },
            Operation::Return,
        ],
    };
    let mut ruleset = RulesetBuilder::default();
    ruleset.provide_capability(Capability::CoreAction(ActionKind::CreatePreventionShield));
    let ruleset = ruleset.freeze().expect("ruleset");
    let player_id = PlayerId(3);
    let object_id = ObjectId::from_parts(12, 1);

    assert_eq!(
        evaluate(
            &NoQueries,
            &ruleset,
            &program,
            vec![
                RuntimeValue::Player(player_id),
                RuntimeValue::Object(ObjectReference::Live(object_id)),
            ],
        ),
        Ok(vec![
            ProgramEffect::CreatePreventionShield {
                target: TargetRef::Player(player_id),
                amount: 3,
            },
            ProgramEffect::CreatePreventionShield {
                target: TargetRef::Object(object_id),
                amount: 3,
            },
        ])
    );
}

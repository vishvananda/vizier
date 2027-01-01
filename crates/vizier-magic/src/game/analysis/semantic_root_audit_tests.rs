//! Random games with real cards. At every decision, each recipient's graph
//! either rejects with a reason or builds a root that re-exports it exactly.
use std::collections::BTreeMap;

use crate::game::test_support::SUPPORTED;
use crate::recipient::{CURSOR_SCHEMA, ObservationCursor, Position, StreamScope};
use crate::state::ZoneKind;
use crate::{
    CardPack, CommandOrigin, HypotheticalPosition, MagicCommand, MagicCommandMeta, MagicEngine,
    MagicOutcome, SemanticIncarnation, SemanticLocation, SemanticRegionHandle,
    SemanticRootHypothesis, SimulationTransition, Target, TargetSelection, ViewerProjection,
};
use vizier_core::{ActorId, ClientCommandId, Hash256, MatchId, PlayerId};

const UNLIMITED: &str = include_str!(concat!(
    env!("CARGO_MANIFEST_DIR"),
    "/../../fixtures/cards/unlimited-candidates.jsonl"
));
const FOREST: &str = "b34bb2dc-c1af-4d77-b0b3-a0fb342a5fc6";
const MOUNTAIN: &str = "a3fb7228-e76b-4e96-a40e-20b5fed75685";
const PLAINS: &str = "bc71ebf6-2056-41f7-be35-b2e5c34afa99";
const BEARS: &str = "14c8f55d-d177-4c25-a931-ebeb9e6062a0";
const GROWTH: &str = "5748ebf1-24e3-499d-ab7c-c2cebd462a24";
const BOLT: &str = "4457ed35-7c10-48c8-9776-456485fdf070";
const ELVES: &str = "68954295-54e3-4303-a6bc-fc4547a4e3a3";
const GIANT: &str = "342199e0-15b6-4824-83da-25caef2592b3";
const FIREBREATHING: &str = "8603bf74-faab-4910-8e45-0f2e3b318efb";
const BRIGADE: &str = "10bc98b0-3fdc-46d1-8d3b-6d160e9dd62f";
const TROLL: &str = "d6329dcc-b450-482a-8ee3-45449f7a4b3d";
const UNICORN: &str = "c071be90-0531-40cc-af46-0cbe80c4ddd4";
const ANGEL: &str = "4b7ac066-e5c7-43e6-9e7e-2739b24a905d";
const CRUSADE: &str = "4692740f-be90-459f-8d90-c4ae71771595";
const HOLY: &str = "9357de36-f8be-4f49-b2c8-9fe9eaf82b07";
const DISENCHANT: &str = "a7e97fa9-4b72-4548-b854-5be5f18a6f1a";
const MOX_PEARL: &str = "824597b8-c89a-47ec-8526-7efc6e24ef0e";

#[path = "semantic_root_adventure_modes_tests.rs"]
mod adventure_modes;
#[path = "semantic_root_attached_restriction_tests.rs"]
mod attached_restrictions;
#[path = "semantic_root_attraction_tests.rs"]
mod attraction;
#[path = "semantic_root_basic_land_search_tests.rs"]
mod basic_land_search;
#[path = "semantic_root_block_control_tests.rs"]
mod block_control;
#[path = "semantic_root_choice_futures.rs"]
mod choice_futures;
#[path = "semantic_root_chosen_movement_tests.rs"]
mod chosen_movement;
#[path = "semantic_root_chroma_tests.rs"]
mod chroma;
#[path = "semantic_root_coin_flip_tests.rs"]
mod coin_flip;
#[path = "semantic_root_combat_group_tests.rs"]
mod combat_groups;
#[path = "semantic_root_constrained_untap_tests.rs"]
mod constrained_untap;
#[path = "semantic_root_coordinated_group_tests.rs"]
mod coordinated_groups;
#[path = "semantic_root_cost_prefix_tests.rs"]
mod cost_prefix;
#[path = "semantic_root_council_dilemma_tests.rs"]
mod council_dilemma;
#[path = "semantic_root_day_night_tests.rs"]
mod day_night;
#[path = "semantic_root_decision_control_tests.rs"]
mod decision_control;
#[path = "semantic_root_discard_choice_tests.rs"]
mod discard_choices;
#[path = "semantic_root_draw_request_tests.rs"]
mod draw_requests;
#[path = "semantic_root_drawn_life_settlement_tests.rs"]
mod drawn_life_settlement;
#[path = "semantic_root_entry_exile_tests.rs"]
mod entry_exile;
#[path = "semantic_root_entry_integer_tests.rs"]
mod entry_integer;
#[path = "semantic_root_entry_mill_tests.rs"]
mod entry_mill;
#[path = "semantic_root_evaluated_hand_inspection_tests.rs"]
mod evaluated_hand_inspection;
#[path = "semantic_root_exile_permission_tests.rs"]
mod exile_permissions;
#[path = "semantic_root_hand_bindings_tests.rs"]
mod hand_bindings;
#[path = "semantic_root_information_key_tests.rs"]
mod information_key;
#[path = "semantic_root_keyword_counter_tests.rs"]
mod keyword_counters;
#[path = "semantic_root_legend_rule_tests.rs"]
mod legend_rule;
#[path = "semantic_root_library_inspection_tests.rs"]
mod library_inspection;
#[path = "semantic_root_library_top_tests.rs"]
mod library_top;
#[path = "semantic_root_mana_choice_tests.rs"]
mod mana_choices;
#[path = "semantic_root_mode_tests.rs"]
mod modes;
#[path = "semantic_root_multiplayer_tests.rs"]
mod multiplayer;
#[path = "semantic_root_multiplayer_group_tests.rs"]
mod multiplayer_groups;
#[path = "semantic_root_noted_mana_tests.rs"]
mod noted_mana;
#[path = "semantic_root_null_world_tests.rs"]
mod null_world;
#[path = "semantic_root_object_choice_tests.rs"]
mod object_choices;
#[path = "semantic_root_object_group_tests.rs"]
mod object_groups;
#[path = "semantic_root_opening_bottom_tests.rs"]
mod opening_bottom;
#[path = "semantic_root_optional_untap_tests.rs"]
mod optional_untap;
#[path = "semantic_root_outside_game_tests.rs"]
mod outside_game;
#[path = "semantic_root_payment_tests.rs"]
mod payments;
#[path = "semantic_root_player_choice_tests.rs"]
mod player_choices;
#[path = "semantic_root_players_selection_tests.rs"]
mod players_selection_views;
#[path = "semantic_root_public_draw_tests.rs"]
mod public_draw;
#[path = "semantic_root_random_block_tests.rs"]
mod random_blocks;
#[path = "semantic_root_random_discard_tests.rs"]
mod random_discard;
#[path = "semantic_root_random_hand_life_tests.rs"]
mod random_hand_life;
#[path = "semantic_root_registered_trigger_tests.rs"]
mod registered_triggers;
#[path = "semantic_root_registered_turn_tests.rs"]
mod registered_turn;
#[path = "semantic_root_resolving_tests.rs"]
mod resolving;
#[path = "semantic_root_retired_resolver_tests.rs"]
mod retired_resolver;
#[path = "semantic_root_scheduled_choice_tests.rs"]
mod scheduled_choices;
#[path = "semantic_root_source_choice_tests.rs"]
mod source_choices;
#[path = "semantic_root_surveil_tests.rs"]
mod surveil;
#[path = "semantic_root_tap_state_tests.rs"]
mod tap_states;
#[path = "semantic_root_target_hand_search_tests.rs"]
mod target_hand_search;
#[path = "semantic_root_targeted_hand_group_tests.rs"]
mod targeted_hand_groups;
#[path = "semantic_root_target_tests.rs"]
mod targets;
#[path = "semantic_root_text_word_tests.rs"]
mod text_words;
#[path = "semantic_root_trigger_order_tests.rs"]
mod trigger_orders;
#[path = "semantic_root_turn_grant_tests.rs"]
mod turn_grants;
#[path = "semantic_root_turn_replacement_tests.rs"]
mod turn_replacements;
#[path = "semantic_root_umbra_armor_tests.rs"]
mod umbra_armor;
#[path = "semantic_root_value_choice_tests.rs"]
mod value_choices;
#[path = "semantic_root_value_history_tests.rs"]
mod value_history;
#[path = "semantic_root_variable_tests.rs"]
mod variables;
#[path = "semantic_root_view_bindings.rs"]
mod view_bindings;
use view_bindings::{
    assert_changed_decision_rejected, assert_missing_chooser_continuation_rejected,
    assert_reordered_target_options_rejected,
};

const RED_GREEN: &[&str] = &[
    FOREST,
    MOUNTAIN,
    FOREST,
    MOUNTAIN,
    FOREST,
    MOUNTAIN,
    FOREST,
    MOUNTAIN,
    BEARS,
    ELVES,
    BEARS,
    GROWTH,
    BOLT,
    GIANT,
    FIREBREATHING,
    BRIGADE,
    TROLL,
    BOLT,
    ELVES,
    GROWTH,
];
const WHITE_GREEN: &[&str] = &[
    PLAINS, FOREST, PLAINS, FOREST, PLAINS, FOREST, PLAINS, FOREST, UNICORN, BEARS, ANGEL, CRUSADE,
    HOLY, GROWTH, UNICORN, BEARS, PLAINS, FOREST, GROWTH, HOLY,
];
const EXPANSION_RED_GREEN: &[&str] = &[
    FOREST,
    MOUNTAIN,
    FOREST,
    MOUNTAIN,
    FOREST,
    MOUNTAIN,
    FOREST,
    MOUNTAIN,
    "031cd561-d9b1-4a0e-bc38-bc09e80563c3", // Mountain Goat (ICE)
    "0464176d-75d2-403a-aa9d-40e85f106d01", // Rime Dryad (ICE)
    "014ca38f-d4ac-4417-bfa8-785a7d6fce43", // Goblin Flotilla (FEM)
    "20aecb7b-7e37-4efe-ac27-f9f9042203f4", // Goblin Grenade (FEM)
    "91fe1075-e170-4575-ae28-8d692f051637", // Elvish Farmer (FEM)
    BOLT,
    GIANT,
    GROWTH,
    BEARS,
    TROLL,
    ELVES,
    "badf0669-9f65-44e3-bf91-6c57ac2fecff", // Kobolds of Kher Keep (LEG)
];
const EXPANSION_WHITE_GREEN: &[&str] = &[
    PLAINS,
    FOREST,
    PLAINS,
    FOREST,
    PLAINS,
    FOREST,
    PLAINS,
    FOREST,
    "d2d9ecea-7925-420e-98b9-2f87f41f387c", // Land Tax (LEG)
    "1c482b20-b423-48ef-b162-53960d43b4f7", // Armor of Faith (ICE)
    UNICORN,
    BEARS,
    ANGEL,
    CRUSADE,
    HOLY,
    GROWTH,
    "d2d9ecea-7925-420e-98b9-2f87f41f387c", // Land Tax (LEG)
    "1c482b20-b423-48ef-b162-53960d43b4f7", // Armor of Faith (ICE)
    "0464176d-75d2-403a-aa9d-40e85f106d01", // Rime Dryad (ICE)
    DISENCHANT,
];

/// The true hidden zones, successors and rights for a recipient's graph.
fn truth(engine: &MagicEngine, graph: &crate::SemanticReferenceGraph) -> SemanticRootHypothesis {
    let mut hypothesis = SemanticRootHypothesis {
        rights: engine
            .recipient_hidden_rights(graph.viewer)
            .expect("rights"),
        ..SemanticRootHypothesis::default()
    };
    for player in graph.players.iter().map(|player| player.id) {
        let cards = |kind| {
            engine
                .objects_in(engine.location(kind, Some(player)))
                .iter()
                .map(|object| engine.card_definition(*object).expect("card"))
                .collect::<Vec<_>>()
        };
        let mut library = cards(ZoneKind::Library);
        library.reverse();
        hypothesis.libraries.insert(player, library);
        hypothesis.hands.insert(
            player,
            if player == graph.viewer {
                graph
                    .recipient_hand
                    .iter()
                    .map(|card| card.definition)
                    .collect()
            } else {
                cards(ZoneKind::Hand)
            },
        );
    }
    // Outside inventories are independent hypothesis facts, including cards
    // removed by concession. Only the viewer's multiset is fixed by the graph.
    for player in &graph.players {
        let mut cards = engine.active_game().players[&player.id]
            .outside_game
            .iter()
            .map(|component| engine.component_definition(*component).unwrap())
            .collect::<Vec<_>>();
        if player.id == graph.viewer {
            cards.sort_unstable();
        }
        hypothesis.outside_game.insert(player.id, cards);
    }
    let rows = graph
        .battlefield
        .iter()
        .chain(graph.zones.iter().flat_map(|zone| &zone.cards))
        .collect::<Vec<_>>();
    let token = |representation: &crate::SemanticRowRepresentation| representation.is_token();
    for snapshot in graph
        .snapshots
        .iter()
        .filter(|snapshot| !token(&snapshot.representation))
    {
        if let Some(row) = rows.iter().find(|row| {
            row.owner == snapshot.owner
                && row.representation.card_definition() == snapshot.representation.card_definition()
                && !hypothesis
                    .successors
                    .values()
                    .any(|used| *used == row.handle)
        }) {
            hypothesis.successors.insert(snapshot.handle, row.handle);
        }
    }
    hypothesis
}

fn try_projected_view(
    engine: &MagicEngine,
    viewer: PlayerId,
) -> Result<crate::PlayerView, crate::PlayerViewError> {
    try_projected_view_with_projection(
        engine,
        viewer,
        &mut ViewerProjection::for_player_view(viewer, 7),
    )
}

fn try_projected_view_with_projection(
    engine: &MagicEngine,
    viewer: PlayerId,
    projection: &mut ViewerProjection,
) -> Result<crate::PlayerView, crate::PlayerViewError> {
    let cursor = ObservationCursor::new(
        StreamScope {
            session: engine.match_id().0,
            recipient: viewer,
            rules: engine.card_pack().ruleset().hash(),
            content: engine.card_pack().canonical_hash(),
            schema: CURSOR_SCHEMA,
        },
        Position {
            sequence: 0,
            digest: Hash256::ZERO,
        },
    )
    .expect("cursor");
    engine.player_view(projection, cursor, |player, kind| {
        Some(SemanticLocation {
            region: SemanticRegionHandle(u64::from(player.0) * 10 + kind as u64 + 1),
            container: None,
        })
    })
}

fn projected_view(engine: &MagicEngine, viewer: PlayerId) -> crate::PlayerView {
    try_projected_view(engine, viewer).expect("player view")
}

#[test]
fn semantic_root_restores_a_visible_cards_face_state() {
    chroma::selected_reveal_binds_recipient_handles_and_rebuilds();
    council_dilemma::numeric_ballots_resolve_ties_unanimity_and_zero_counts_from_recipient_roots();
    chosen_movement::chosen_return_surveil_rebuilds_without_repeating_the_return();
    attached_restrictions::static_restriction_payments_restore_each_prefix_and_refuse_forgery();
    hand_bindings::recipient_root_binds_hand_handles_by_definition();
    let pack = CardPack::from_json_lines(
        r#"{"oracle_id":"b34bb2dc-c1af-4d77-b0b3-a0fb342a5fc6","name":"Forest","layout":"normal","mana_cost":"","type_line":"Basic Land — Forest","oracle_text":"{T}: Add {G}."}"#,
    )
    .expect("pack");
    let forest = pack.id_for_oracle(FOREST).expect("forest");
    let mut engine = MagicEngine::new_with_opening_hands(
        MatchId([81; 16]),
        [81; 32],
        pack.clone(),
        [
            (PlayerId(1), vec![forest; 2]),
            (PlayerId(2), vec![forest; 2]),
        ],
        1,
    )
    .expect("engine");
    let source = engine.objects_in(engine.location(ZoneKind::Hand, Some(PlayerId(1))))[0];
    let outcome = engine.submit(
        MagicCommandMeta {
            match_id: engine.match_id(),
            command_id: ClientCommandId(1),
            actor: ActorId(1),
            player: PlayerId(1),
            base_revision: engine.state.revision,
            origin: CommandOrigin::Player,
        },
        MagicCommand::PlayLand { object: source },
    );
    assert!(matches!(outcome, MagicOutcome::Committed(_)), "{outcome:?}");
    let permanent = engine.objects_in(engine.location(ZoneKind::Battlefield, None))[0];
    let crate::state::Representation::CardLike(card) = &mut engine
        .state
        .objects_mut()
        .get_mut(permanent)
        .unwrap()
        .representation
    else {
        panic!("card-like permanent");
    };
    card.face.orientation = crate::state::FaceOrientation::Flipped;
    let graph = engine.semantic_reference_graph(PlayerId(1)).expect("graph");
    let root = MagicEngine::from_semantic_graph(
        MatchId([82; 16]),
        [82; 32],
        pack,
        &graph,
        &truth(&engine, &graph),
    )
    .expect("root");
    assert_eq!(
        root.semantic_reference_graph(PlayerId(1))
            .expect("root graph"),
        graph
    );
}

#[test]
fn semantic_root_restores_chosen_copiable_characteristics() {
    use crate::state::{CopyState, MagicEventKind, ObjectReference, RuleTag, RulesSource};
    use crate::{PuzzleCard, PuzzleSetup};

    let pack = CardPack::from_json_lines(concat!(
        r#"{"oracle_id":"dccf2ca8-8c87-41c9-8373-351859396d05","name":"Primal Clay","layout":"normal","mana_cost":"{4}","type_line":"Artifact Creature — Shapeshifter","oracle_text":"As this creature enters, it becomes your choice of a 3/3 artifact creature, a 2/2 artifact creature with flying, or a 1/6 Wall artifact creature with defender in addition to its other types.","power":"*","toughness":"*"}"#,
        "\n",
        r#"{"oracle_id":"b34bb2dc-c1af-4d77-b0b3-a0fb342a5fc6","name":"Forest","layout":"normal","mana_cost":"","type_line":"Basic Land — Forest","oracle_text":"{T}: Add {G}."}"#,
    ))
    .expect("pack");
    let clay = pack
        .id_for_oracle("dccf2ca8-8c87-41c9-8373-351859396d05")
        .expect("clay");
    let forest = pack.id_for_oracle(FOREST).expect("forest");
    let card = |definition, owner, zone| PuzzleCard {
        definition,
        owner,
        zone,
        tapped: false,
        plus_one_counters: 0,
        attached_to: None,
    };
    let mut cards = vec![
        card(clay, PlayerId(1), ZoneKind::Battlefield),
        card(forest, PlayerId(1), ZoneKind::Battlefield),
    ];
    for player in [PlayerId(1), PlayerId(2)] {
        cards.extend((0..8).map(|_| card(forest, player, ZoneKind::Library)));
    }
    let mut engine = MagicEngine::new_puzzle(
        MatchId([137; 16]),
        [137; 32],
        pack.clone(),
        &PuzzleSetup {
            life: [20, 20],
            cards,
        },
    )
    .expect("engine");
    let battlefield = engine.objects_in(engine.location(ZoneKind::Battlefield, None));
    let clay_object = *battlefield
        .iter()
        .find(|object| engine.card_definition(**object) == Some(clay))
        .expect("clay object");
    let forest_object = *battlefield
        .iter()
        .find(|object| engine.card_definition(**object) == Some(forest))
        .expect("forest object");
    let mut copiable = crate::state::derive_copiable_values(
        &engine.state,
        engine.pack.catalog(),
        &engine.characteristic_rules,
        clay_object,
    )
    .expect("copiable values");
    copiable.power = Some(3.into());
    copiable.toughness = Some(3.into());
    let outcome = engine.commit_with_state_based(
        MagicCommandMeta {
            match_id: engine.match_id(),
            command_id: ClientCommandId(1),
            actor: ActorId(1),
            player: PlayerId(1),
            base_revision: engine.state.revision,
            origin: CommandOrigin::System,
        },
        RulesSource::Rule(RuleTag(999)),
        vec![MagicEventKind::CopyStateChanged {
            object: clay_object,
            before: None,
            after: Some(Box::new(CopyState {
                copiable,
                copied_from: ObjectReference::Live(forest_object),
                creator: None,
                established_at: engine.state.next_timestamp,
                beneath: Vec::new(),
                other_face: None,
                other_face_nonmodal: false,
            })),
        }],
        PlayerId(1),
    );
    assert!(matches!(outcome, MagicOutcome::Committed(_)), "{outcome:?}");
    let graph = engine.semantic_reference_graph(PlayerId(1)).expect("graph");
    let (root, bindings) = MagicEngine::from_semantic_graph_with_bindings(
        MatchId([138; 16]),
        [138; 32],
        pack,
        &graph,
        &truth(&engine, &graph),
    )
    .expect("root");
    assert_eq!(
        root.semantic_reference_graph(PlayerId(1))
            .expect("root graph"),
        graph
    );
    let clay_handle = graph
        .battlefield
        .iter()
        .find(|row| row.representation.card_definition() == Some(clay))
        .expect("clay row")
        .handle;
    let root_clay = bindings[&clay_handle];
    let current = root
        .rules_query()
        .current_characteristics(root_clay)
        .expect("root clay characteristics");
    assert_eq!(current.power, Some(3.into()));
    assert_eq!(current.toughness, Some(3.into()));
}

#[test]
fn pending_entry_color_builds_an_independent_recipient_root() {
    let pack = CardPack::from_json_lines(
        r#"{"oracle_id":"00000000-0000-4000-8000-000000000963","name":"Entry Prism","layout":"normal","mana_cost":"{0}","type_line":"Artifact","oracle_text":"As this artifact enters, choose a color and an opponent."}"#,
    )
    .expect("pack");
    let card = pack
        .id_for_oracle("00000000-0000-4000-8000-000000000963")
        .expect("entry card");
    let mut engine = MagicEngine::new_with_opening_hands(
        MatchId([39; 16]),
        [39; 32],
        pack.clone(),
        [(PlayerId(1), vec![card; 2]), (PlayerId(2), vec![card; 2])],
        1,
    )
    .expect("engine");
    let source = engine.objects_in(engine.location(ZoneKind::Hand, Some(PlayerId(1))))[0];
    for (player, id, command) in [
        (PlayerId(1), 1, MagicCommand::CastSpell { object: source }),
        (PlayerId(1), 2, MagicCommand::PassPriority),
        (PlayerId(2), 3, MagicCommand::PassPriority),
    ] {
        let meta = MagicCommandMeta {
            match_id: engine.match_id(),
            command_id: ClientCommandId(id),
            actor: ActorId(u64::from(player.0)),
            player,
            base_revision: engine.state.revision,
            origin: CommandOrigin::Player,
        };
        let outcome = engine.submit(meta, command);
        if id == 3 {
            assert!(matches!(outcome, MagicOutcome::SuspendedModes(_)));
        } else {
            assert!(matches!(outcome, MagicOutcome::Committed(_)));
        }
    }
    let viewer = PlayerId(1);
    let graph = engine.semantic_reference_graph(viewer).expect("graph");
    assert!(graph.pending);
    assert!(graph.pending_modes.is_none());
    assert!(graph.pending_entry_values.is_some());
    let (root, bindings) = MagicEngine::from_semantic_graph_with_bindings(
        MatchId([40; 16]),
        [40; 32],
        pack,
        &graph,
        &truth(&engine, &graph),
    )
    .expect("independent root");
    assert_eq!(
        root.semantic_reference_graph(viewer).expect("root graph"),
        graph
    );
    let original = HypotheticalPosition::new(engine, 39, BTreeMap::new());
    let rebuilt = HypotheticalPosition::new(root, 40, bindings);
    let answers = rebuilt.pending_answers(5).expect("rebuilt answers");
    assert_eq!(
        answers,
        original.pending_answers(5).expect("original answers")
    );
    let mut opponent_baseline = None;
    for answer in answers.choices {
        let SimulationTransition::Complete {
            position: actual, ..
        } = original
            .fork_after_answer(&answer, 1024)
            .expect("original resume")
        else {
            panic!("original resume did not complete")
        };
        let SimulationTransition::Complete {
            position: hypothetical,
            ..
        } = rebuilt
            .fork_after_answer(&answer, 1024)
            .expect("rebuilt resume")
        else {
            panic!("rebuilt resume did not complete")
        };
        let actual_graph = actual
            .engine
            .semantic_reference_graph(viewer)
            .expect("original result");
        assert_eq!(
            hypothetical
                .engine
                .semantic_reference_graph(viewer)
                .expect("rebuilt result"),
            actual_graph
        );
        let selected = actual_graph
            .pending_entry_values
            .as_ref()
            .expect("second entry declaration");
        assert_eq!(selected.chosen.len(), 1);
        let opponent_graph = actual
            .engine
            .semantic_reference_graph(PlayerId(2))
            .expect("opponent graph");
        assert!(opponent_graph.pending);
        assert!(opponent_graph.pending_entry_values.is_none());
        if let Some(baseline) = &opponent_baseline {
            assert_eq!(&opponent_graph, baseline, "prior choice leaked to opponent");
        } else {
            opponent_baseline = Some(opponent_graph);
        }
        let (second_root, second_bindings) = MagicEngine::from_semantic_graph_with_bindings(
            MatchId([41; 16]),
            [41; 32],
            actual.engine.pack.clone(),
            &actual_graph,
            &truth(&actual.engine, &actual_graph),
        )
        .expect("root after first entry answer");
        assert_eq!(
            second_root
                .semantic_reference_graph(viewer)
                .expect("second graph"),
            actual_graph
        );
        let second = HypotheticalPosition::new(second_root, 41, second_bindings);
        let second_answers = second.pending_answers(4).expect("second answers");
        assert_eq!(
            second_answers,
            actual.pending_answers(4).expect("original second answers")
        );
        let choice = second_answers.choices.first().expect("opponent choice");
        let SimulationTransition::Complete {
            position: final_actual,
            ..
        } = actual
            .fork_after_answer(choice, 1024)
            .expect("original second resume")
        else {
            panic!("original second resume did not complete")
        };
        let SimulationTransition::Complete {
            position: final_root,
            ..
        } = second
            .fork_after_answer(choice, 1024)
            .expect("rebuilt second resume")
        else {
            panic!("rebuilt second resume did not complete")
        };
        assert_eq!(
            final_root
                .engine
                .semantic_reference_graph(viewer)
                .expect("final root"),
            final_actual
                .engine
                .semantic_reference_graph(viewer)
                .expect("final actual")
        );
    }
}

#[test]
fn pending_cast_modes_build_an_independent_recipient_root() {
    let pack = CardPack::from_json_lines(
        r#"{"oracle_id":"8da8644c-75a1-4fe9-8e94-900d948d631c","name":"Healing Salve","layout":"normal","mana_cost":"{0}","type_line":"Instant","oracle_text":"Choose one —\n• Target player gains 3 life.\n• Prevent the next 3 damage that would be dealt to any target this turn."}"#,
    )
    .expect("pack");
    let card = pack
        .id_for_oracle("8da8644c-75a1-4fe9-8e94-900d948d631c")
        .expect("salve");
    let viewer = PlayerId(1);
    let mut engine = MagicEngine::new_with_opening_hands(
        MatchId([41; 16]),
        [41; 32],
        pack.clone(),
        [(viewer, vec![card; 2]), (PlayerId(2), vec![card; 2])],
        1,
    )
    .expect("engine");
    let source = engine.objects_in(engine.location(ZoneKind::Hand, Some(viewer)))[0];
    let outcome = engine.submit(
        MagicCommandMeta {
            match_id: engine.match_id(),
            command_id: ClientCommandId(1),
            actor: ActorId(1),
            player: viewer,
            base_revision: engine.state.revision,
            origin: CommandOrigin::Player,
        },
        MagicCommand::CastSpell { object: source },
    );
    assert!(
        matches!(outcome, MagicOutcome::SuspendedModes(_)),
        "{outcome:?}"
    );
    let graph = engine.semantic_reference_graph(viewer).expect("graph");
    let opponent = engine
        .semantic_reference_graph(PlayerId(2))
        .expect("opponent graph");
    assert!(opponent.pending && opponent.pending_modes.is_none());
    let view = projected_view(&engine, viewer);
    let pending = view
        .recipient()
        .graph()
        .pending_modes
        .as_ref()
        .expect("view mode continuation");
    let crate::SemanticPendingSubject::Cast(spell) = pending.subject else {
        panic!("casting subject")
    };
    assert!(
        view.view()
            .players
            .iter()
            .find(|player| player.id == viewer)
            .expect("chooser")
            .hand
            .iter()
            .any(|card| card.handle == spell.0)
    );
    let opponent_view = projected_view(&engine, PlayerId(2));
    assert!(opponent_view.recipient().graph().pending_modes.is_none());
    assert!(opponent_view.view().mode.is_none());
    assert!(
        graph
            .pending_modes
            .as_ref()
            .is_some_and(|modes| matches!(modes.subject, crate::SemanticPendingSubject::Cast(_)))
    );
    assert!(graph.recipient_hand.iter().any(|card| {
        graph.pending_modes.as_ref().is_some_and(|modes| {
            matches!(modes.subject, crate::SemanticPendingSubject::Cast(handle) if card.handle == handle)
        })
    }));
    let (root, bindings) = MagicEngine::from_semantic_graph_with_bindings(
        MatchId([42; 16]),
        [42; 32],
        pack,
        &graph,
        &truth(&engine, &graph),
    )
    .expect("independent root");
    assert_eq!(
        root.semantic_reference_graph(viewer).expect("root graph"),
        graph
    );
    let original = HypotheticalPosition::new(engine, 41, BTreeMap::new());
    let rebuilt = HypotheticalPosition::new(root, 42, bindings);
    let answers = rebuilt.pending_answers(5).expect("rebuilt answers");
    assert_eq!(
        answers,
        original.pending_answers(5).expect("original answers")
    );
    for answer in answers.choices {
        let SimulationTransition::Complete {
            position: actual, ..
        } = original
            .fork_after_answer(&answer, 1024)
            .expect("original answer")
        else {
            panic!("original mode answer did not complete")
        };
        let SimulationTransition::Complete {
            position: hypothetical,
            ..
        } = rebuilt
            .fork_after_answer(&answer, 1024)
            .expect("rebuilt answer")
        else {
            panic!("rebuilt mode answer did not complete")
        };
        assert_eq!(
            hypothetical
                .engine
                .semantic_reference_graph(viewer)
                .expect("rebuilt result"),
            actual
                .engine
                .semantic_reference_graph(viewer)
                .expect("original result")
        );
    }
}

#[test]
fn pending_targeted_cast_payment_rebuilds_from_chooser_view() {
    let pack = CardPack::from_json_lines(
        r#"{"oracle_id":"a3fb7228-e76b-4e96-a40e-20b5fed75685","name":"Mountain","layout":"normal","mana_cost":"","type_line":"Basic Land — Mountain","oracle_text":"{T}: Add {R}."}
{"oracle_id":"4457ed35-7c10-48c8-9776-456485fdf070","name":"Lightning Bolt","layout":"normal","mana_cost":"{R}","type_line":"Instant","oracle_text":"Lightning Bolt deals 3 damage to any target."}"#,
    )
    .expect("pack");
    let mountain = pack.id_for_oracle(MOUNTAIN).expect("mountain");
    let bolt = pack.id_for_oracle(BOLT).expect("bolt");
    let viewer = PlayerId(1);
    let mut engine = MagicEngine::new_with_opening_hands(
        MatchId([51; 16]),
        [51; 32],
        pack.clone(),
        [
            (viewer, vec![mountain, bolt, bolt]),
            (PlayerId(2), vec![mountain, bolt, bolt]),
        ],
        3,
    )
    .expect("engine");
    let meta = |engine: &MagicEngine, id| MagicCommandMeta {
        match_id: engine.match_id(),
        command_id: ClientCommandId(id),
        actor: ActorId(1),
        player: viewer,
        base_revision: engine.state.revision,
        origin: CommandOrigin::Player,
    };
    let hand = engine.objects_in(engine.location(ZoneKind::Hand, Some(viewer)));
    let land = *hand
        .iter()
        .find(|object| engine.card_definition(**object) == Some(mountain))
        .expect("land");
    let spell = *hand
        .iter()
        .find(|object| engine.card_definition(**object) == Some(bolt))
        .expect("spell");
    assert!(matches!(
        engine.submit(meta(&engine, 1), MagicCommand::PlayLand { object: land }),
        MagicOutcome::Committed(_)
    ));
    let MagicOutcome::Suspended(targets) =
        engine.submit(meta(&engine, 2), MagicCommand::CastSpell { object: spell })
    else {
        panic!("cast did not request a target")
    };
    assert_reordered_target_options_rejected(&pack, &projected_view(&engine, viewer));
    let opponent_before_payment = projected_view(&engine, PlayerId(2));
    let outcome = engine.submit(
        meta(&engine, 2),
        MagicCommand::ChooseTargets {
            decision_id: targets.id,
            decision_revision: targets.expected_revision,
            groups: vec![TargetSelection {
                group_id: targets.groups[0].id,
                targets: vec![Target::Player(PlayerId(2))],
                divisions: Vec::new(),
            }],
        },
    );
    assert!(
        matches!(outcome, MagicOutcome::SuspendedPayment(_)),
        "{outcome:?}"
    );
    let graph = engine.semantic_reference_graph(viewer).expect("graph");
    let payment = graph.pending_payment.as_ref().expect("payment");
    let crate::SemanticPendingSubject::Cast(spell) = payment.subject else {
        panic!("cast payment")
    };
    assert!(graph.recipient_hand.iter().any(|card| card.handle == spell));
    assert_eq!(payment.announcement.target_groups.len(), 1);
    assert_eq!(
        payment.announcement.target_groups[0],
        vec![crate::SemanticReferenceTarget::Player(PlayerId(2))]
    );
    let view = projected_view(&engine, viewer);
    let view_payment = view
        .recipient()
        .graph()
        .pending_payment
        .as_ref()
        .expect("view payment");
    let crate::SemanticPendingSubject::Cast(view_spell) = view_payment.subject else {
        panic!("view cast payment")
    };
    assert!(
        view.recipient()
            .graph()
            .recipient_hand
            .iter()
            .any(|card| card.handle == view_spell)
    );
    assert_eq!(view_payment.announcement, payment.announcement);
    let opponent = projected_view(&engine, PlayerId(2));
    assert!(opponent.recipient().graph().pending);
    assert!(opponent.recipient().graph().pending_payment.is_none());
    assert_eq!(opponent, opponent_before_payment);
    assert_missing_chooser_continuation_rejected(&pack, &view);
    let (root, bindings) = MagicEngine::from_semantic_graph_with_bindings(
        MatchId([52; 16]),
        [52; 32],
        pack.clone(),
        &graph,
        &truth(&engine, &graph),
    )
    .expect("independent root");
    assert_eq!(
        root.semantic_reference_graph(viewer).expect("root graph"),
        graph
    );
    let original = HypotheticalPosition::new(engine, 51, BTreeMap::new());
    let rebuilt = HypotheticalPosition::new(root, 52, bindings);
    let rebuilt_actions = rebuilt.legal_actions(16).expect("rebuilt actions");
    let original_actions = original.legal_actions(16).expect("original actions");
    assert_eq!(rebuilt_actions.complete, original_actions.complete);
    assert_eq!(rebuilt_actions.actions, original_actions.actions);
    let source = rebuilt_actions
        .actions
        .iter()
        .find(|action| matches!(action.kind, crate::SimulationActionKind::PaySource { .. }))
        .expect("mana source");
    let SimulationTransition::Complete {
        position: actual, ..
    } = original.fork_after(source, 1024).expect("original payment")
    else {
        panic!("original payment did not complete")
    };
    let SimulationTransition::Complete {
        position: hypothetical,
        ..
    } = rebuilt.fork_after(source, 1024).expect("rebuilt payment")
    else {
        panic!("rebuilt payment did not complete")
    };
    assert_eq!(
        hypothetical
            .engine
            .semantic_reference_graph(viewer)
            .expect("rebuilt after source"),
        actual
            .engine
            .semantic_reference_graph(viewer)
            .expect("original after source")
    );
    let selected_graph = assert_staged_payment_views(&actual, viewer, &opponent_before_payment);
    let (selected_root, selected_bindings) = MagicEngine::from_semantic_graph_with_bindings(
        MatchId([55; 16]),
        [55; 32],
        pack.clone(),
        &selected_graph,
        &truth(&actual.engine, &selected_graph),
    )
    .expect("root after source selection");
    assert_eq!(
        selected_root
            .semantic_reference_graph(viewer)
            .expect("selected root graph"),
        selected_graph
    );
    let selected_position = HypotheticalPosition::new(selected_root, 55, selected_bindings);
    let selected_actions = selected_position
        .legal_actions(16)
        .expect("selected actions");
    let actual_actions = actual.legal_actions(16).expect("actual selected actions");
    assert_eq!(selected_actions.actions, actual_actions.actions);
    let mut forged = selected_graph.clone();
    forged
        .pending_payment
        .as_mut()
        .expect("payment")
        .selected_sources[0]
        .ability_ordinal = u32::MAX;
    assert!(matches!(
        MagicEngine::from_semantic_graph(
            MatchId([56; 16]),
            [56; 32],
            pack,
            &forged,
            &truth(&actual.engine, &selected_graph),
        ),
        Err(crate::SimulationError::InvalidObservation)
    ));
}

fn assert_staged_payment_views(
    actual: &HypotheticalPosition,
    viewer: PlayerId,
    opponent_before_payment: &crate::PlayerView,
) -> crate::SemanticReferenceGraph {
    let selected_graph = actual
        .engine
        .semantic_reference_graph(viewer)
        .expect("selected graph");
    assert_eq!(
        selected_graph
            .pending_payment
            .as_ref()
            .expect("selected payment")
            .selected_sources
            .len(),
        1
    );
    let selected_view = projected_view(&actual.engine, viewer);
    let staged = selected_view
        .recipient()
        .graph()
        .pending_payment
        .as_ref()
        .expect("view payment")
        .selected_sources[0]
        .source
        .0;
    assert!(
        !selected_view
            .view()
            .battlefield
            .iter()
            .find(|card| card.handle == staged)
            .expect("staged source on battlefield")
            .tapped,
        "a selected mana source is not committed tap state"
    );
    let opponent_after_source = projected_view(&actual.engine, PlayerId(2));
    assert!(
        opponent_after_source
            .recipient()
            .graph()
            .pending_payment
            .is_none()
    );
    assert!(
        opponent_after_source
            .view()
            .battlefield
            .iter()
            .all(|card| !card.tapped)
    );
    assert_eq!(&opponent_after_source, opponent_before_payment);
    selected_graph
}

#[test]
fn pending_disenchant_payment_preserves_object_target_handle() {
    let pack = crate::game::test_support::supported_playtest_pack();
    let plains = pack.id_for_oracle(PLAINS).expect("plains");
    let mox = pack.id_for_oracle(MOX_PEARL).expect("mox");
    let disenchant = pack.id_for_oracle(DISENCHANT).expect("disenchant");
    let viewer = PlayerId(1);
    let mut engine = MagicEngine::new_with_opening_hands(
        MatchId([53; 16]),
        [53; 32],
        pack.clone(),
        [
            (viewer, vec![plains, mox, disenchant]),
            (PlayerId(2), vec![plains, mox, disenchant]),
        ],
        3,
    )
    .expect("engine");
    let meta = |engine: &MagicEngine, player: PlayerId, id| MagicCommandMeta {
        match_id: engine.match_id(),
        command_id: ClientCommandId(id),
        actor: ActorId(u64::from(player.0)),
        player,
        base_revision: engine.state.revision,
        origin: CommandOrigin::Player,
    };
    let hand = engine.objects_in(engine.location(ZoneKind::Hand, Some(viewer)));
    let land = *hand
        .iter()
        .find(|object| engine.card_definition(**object) == Some(plains))
        .expect("plains in hand");
    let artifact = *hand
        .iter()
        .find(|object| engine.card_definition(**object) == Some(mox))
        .expect("mox in hand");
    let spell = *hand
        .iter()
        .find(|object| engine.card_definition(**object) == Some(disenchant))
        .expect("disenchant in hand");
    assert!(matches!(
        engine.submit(
            meta(&engine, viewer, 1),
            MagicCommand::PlayLand { object: land }
        ),
        MagicOutcome::Committed(_)
    ));
    let artifact_cast = engine.submit(
        meta(&engine, viewer, 2),
        MagicCommand::CastSpell { object: artifact },
    );
    match artifact_cast {
        MagicOutcome::SuspendedPayment(payment) => assert!(matches!(
            engine.submit(
                meta(&engine, viewer, 2),
                MagicCommand::ChoosePayment {
                    decision_id: payment.id,
                    decision_revision: payment.expected_revision,
                    choice: crate::ManaPaymentChoice::Pay(crate::PaymentSelection::default()),
                }
            ),
            MagicOutcome::Committed(_)
        )),
        MagicOutcome::Committed(_) => {}
        other @ (MagicOutcome::SuspendedValueChoice(_)
        | MagicOutcome::Rejected(_)
        | MagicOutcome::SuspendedVariables(_)
        | MagicOutcome::SuspendedModes(_)
        | MagicOutcome::Suspended(_)
        | MagicOutcome::SuspendedObjectChoice(_)
        | MagicOutcome::SuspendedTapState(_)
        | MagicOutcome::SuspendedBasicLandType(_)
        | MagicOutcome::SuspendedTextWord(_)
        | MagicOutcome::SuspendedManaAbility(_)
        | MagicOutcome::SuspendedDamageOrder(_)
        | MagicOutcome::SuspendedReplacement(_)
        | MagicOutcome::SuspendedObjectGroup(_)
        | MagicOutcome::SuspendedProliferate(_)
        | MagicOutcome::SuspendedVenture(_)
        | MagicOutcome::SuspendedComponent(_)
        | MagicOutcome::SuspendedDiscardPlacement(_)
        | MagicOutcome::DecisionAborted
        | MagicOutcome::WorkYield(_)
        | MagicOutcome::Faulted(_)) => panic!("mox cast failed: {other:?}"),
    }
    for (player, id) in [(viewer, 3), (PlayerId(2), 4)] {
        assert!(matches!(
            engine.submit(meta(&engine, player, id), MagicCommand::PassPriority),
            MagicOutcome::Committed(_)
        ));
    }
    let target = *engine
        .objects_in(engine.location(ZoneKind::Battlefield, None))
        .iter()
        .find(|object| engine.card_definition(**object) == Some(mox))
        .expect("resolved mox");
    let MagicOutcome::Suspended(targets) = engine.submit(
        meta(&engine, viewer, 5),
        MagicCommand::CastSpell { object: spell },
    ) else {
        panic!("disenchant did not request a target")
    };
    let target_graph = engine
        .semantic_reference_graph(viewer)
        .expect("target graph");
    let target_handle = target_graph
        .battlefield
        .iter()
        .find(|row| row.representation.card_definition() == Some(mox))
        .expect("target row")
        .handle;
    assert!(
        target_graph
            .pending_targets
            .as_ref()
            .expect("targets")
            .groups[0]
            .legal_targets
            .contains(&crate::SemanticReferenceTarget::Object(
                crate::SemanticObjectReference::Present(target_handle)
            ))
    );
    let (target_root, _) = MagicEngine::from_semantic_graph_with_bindings(
        MatchId([52; 16]),
        [52; 32],
        pack.clone(),
        &target_graph,
        &truth(&engine, &target_graph),
    )
    .expect("independent target root");
    assert_eq!(
        target_root
            .semantic_reference_graph(viewer)
            .expect("root graph"),
        target_graph
    );
    let outcome = engine.submit(
        meta(&engine, viewer, 5),
        MagicCommand::ChooseTargets {
            decision_id: targets.id,
            decision_revision: targets.expected_revision,
            groups: vec![TargetSelection {
                group_id: targets.groups[0].id,
                targets: vec![Target::Object(target)],
                divisions: Vec::new(),
            }],
        },
    );
    assert!(
        matches!(outcome, MagicOutcome::SuspendedPayment(_)),
        "{outcome:?}"
    );
    let graph = engine.semantic_reference_graph(viewer).expect("graph");
    let target_handle = graph
        .battlefield
        .iter()
        .find(|row| row.representation.card_definition() == Some(mox))
        .expect("target row")
        .handle;
    assert_eq!(
        graph
            .pending_payment
            .as_ref()
            .expect("payment")
            .announcement
            .target_groups[0],
        vec![crate::SemanticReferenceTarget::Object(
            crate::SemanticObjectReference::Present(target_handle)
        )]
    );
    let (root, _) = MagicEngine::from_semantic_graph_with_bindings(
        MatchId([54; 16]),
        [54; 32],
        pack,
        &graph,
        &truth(&engine, &graph),
    )
    .expect("independent root");
    assert_eq!(
        root.semantic_reference_graph(viewer).expect("root graph"),
        graph
    );
}

#[test]
fn pending_spell_modes_build_an_independent_recipient_root() {
    let pack = CardPack::from_json_lines(
        r#"{"oracle_id":"00000000-0000-4000-8000-000000000174","name":"Malleable Test Construct","layout":"normal","mana_cost":"{0}","type_line":"Artifact Creature — Shapeshifter","oracle_text":"As this creature enters, it becomes your choice of a 3/3 artifact creature, a 2/2 artifact creature with flying, or a 1/6 Wall artifact creature with defender in addition to its other types. (A creature with defender can't attack.)","power":"*","toughness":"*"}"#,
    )
    .expect("pack");
    let card = pack
        .id_for_oracle("00000000-0000-4000-8000-000000000174")
        .expect("card");
    let mut engine = MagicEngine::new_with_opening_hands(
        MatchId([37; 16]),
        [37; 32],
        pack.clone(),
        [(PlayerId(1), vec![card; 2]), (PlayerId(2), vec![card; 2])],
        1,
    )
    .expect("engine");
    let source = engine.objects_in(engine.location(ZoneKind::Hand, Some(PlayerId(1))))[0];
    for (player, id, command) in [
        (PlayerId(1), 1, MagicCommand::CastSpell { object: source }),
        (PlayerId(1), 2, MagicCommand::PassPriority),
        (PlayerId(2), 3, MagicCommand::PassPriority),
    ] {
        let meta = MagicCommandMeta {
            match_id: engine.match_id(),
            command_id: ClientCommandId(id),
            actor: ActorId(u64::from(player.0)),
            player,
            base_revision: engine.state.revision,
            origin: CommandOrigin::Player,
        };
        let outcome = engine.submit(meta, command);
        if id == 3 {
            assert!(matches!(outcome, MagicOutcome::SuspendedModes(_)));
        } else {
            assert!(matches!(outcome, MagicOutcome::Committed(_)));
        }
    }
    let viewer = PlayerId(1);
    let graph = engine.semantic_reference_graph(viewer).expect("graph");
    assert!(graph.pending);
    assert!(graph.pending_modes.is_some());
    let (root, bindings) = MagicEngine::from_semantic_graph_with_bindings(
        MatchId([38; 16]),
        [38; 32],
        pack,
        &graph,
        &truth(&engine, &graph),
    )
    .expect("independent root");
    assert_eq!(
        root.semantic_reference_graph(viewer).expect("root graph"),
        graph
    );
    let original = HypotheticalPosition::new(engine, 37, BTreeMap::new());
    let rebuilt = HypotheticalPosition::new(root, 38, bindings);
    let answers = rebuilt.pending_answers(3).expect("rebuilt answers");
    assert_eq!(
        answers,
        original.pending_answers(3).expect("original answers")
    );
    for answer in answers.choices {
        let SimulationTransition::Complete {
            position: actual, ..
        } = original
            .fork_after_answer(&answer, 1024)
            .expect("original resume")
        else {
            panic!("original resume did not complete")
        };
        let SimulationTransition::Complete {
            position: hypothetical,
            ..
        } = rebuilt
            .fork_after_answer(&answer, 1024)
            .expect("rebuilt resume")
        else {
            panic!("rebuilt resume did not complete")
        };
        assert_eq!(
            hypothetical
                .engine
                .semantic_reference_graph(viewer)
                .expect("rebuilt result"),
            actual
                .engine
                .semantic_reference_graph(viewer)
                .expect("original result")
        );
    }
}

#[path = "semantic_root_audit_random_tests.rs"]
mod random;

#[path = "semantic_root_search_tests.rs"]
mod search;

#[path = "semantic_root_sequences_tests.rs"]
mod sequence_waits;

#[path = "semantic_root_loop_tests.rs"]
mod loop_waits;

#[path = "semantic_root_nightshade_tests.rs"]
mod nightshade;

use super::*;
#[path = "player_view_history_tests.rs"]
mod history;
#[path = "player_view_history_session_tests.rs"]
mod history_session;
#[path = "player_view_retained_scenario_tests.rs"]
mod retained_scenario;
#[path = "player_view_speed_tests.rs"]
mod speed;
#[path = "player_view_starting_player_tests.rs"]
mod starting_player;
use crate::recipient::{CURSOR_SCHEMA, Position, StreamScope};
use crate::{
    AnalysisHandle, CardPack, CommandOrigin, MagicCommandMeta, MagicOutcome, SemanticRegionHandle,
    SimulationActionKind, sample_root_hypothesis,
};
use std::collections::BTreeMap;
use vizier_content_magic::{CardDefId, ReminderPolicy, RulesTextRenderer};
use vizier_core::{ActorId, ClientCommandId, DecisionId, Hash256, PlayerId};

fn fixture() -> MagicEngine {
    let pack = CardPack::from_json_lines(include_str!(concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/../../fixtures/analysis/generic-decisions.jsonl"
    )))
    .unwrap();
    let land = pack
        .id_for_oracle("a3fb7228-e76b-4e96-a40e-20b5fed75685")
        .unwrap();
    MagicEngine::new_with_opening_hands(
        MatchId([72; 16]),
        [72; 32],
        pack,
        [(PlayerId(1), vec![land; 3]), (PlayerId(2), vec![land; 3])],
        2,
    )
    .unwrap()
}

fn cursor(engine: &MagicEngine, viewer: PlayerId) -> ObservationCursor {
    ObservationCursor::new(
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
    .unwrap()
}

fn player_view(
    engine: &MagicEngine,
    projection: &mut ViewerProjection,
) -> Result<PlayerView, PlayerViewError> {
    let viewer = projection.viewer();
    engine.player_view(projection, cursor(engine, viewer), |player, kind| {
        Some(SemanticLocation {
            region: SemanticRegionHandle(u64::from(player.0) * 10 + kind as u64 + 1),
            container: None,
        })
    })
}

fn move_opening_lion(
    engine: &mut MagicEngine,
    lion: CardDefId,
    destination: crate::state::ZoneKind,
    command_id: u64,
) {
    let player = PlayerId(2);
    let object = engine
        .objects_in(engine.location(crate::state::ZoneKind::Battlefield, None))
        .iter()
        .copied()
        .find(|object| engine.card_definition(*object) == Some(lion))
        .expect("opening lion");
    let request = crate::state::ZoneChangeRequest::move_to(
        object,
        engine.state.active_game_id(),
        engine.location(destination, Some(player)),
        crate::state::RegionPlacement::Top,
        crate::state::ObjectRole::ZoneCard,
    );
    let batch = engine.zone_batch(&[request]).expect("move opening lion");
    let meta = MagicCommandMeta {
        match_id: engine.match_id(),
        command_id: ClientCommandId(command_id),
        actor: ActorId(1),
        player: PlayerId(1),
        base_revision: engine.state.revision,
        origin: CommandOrigin::System,
    };
    assert!(matches!(
        engine.commit(
            meta,
            crate::state::RulesSource::Rule(crate::state::RuleTag(104)),
            vec![crate::state::MagicEventKind::ZoneChanged(batch)],
        ),
        MagicOutcome::Committed(_)
    ));
}

fn opening_permanent_fixture() -> (
    MagicEngine,
    CardPack,
    BTreeMap<PlayerId, Vec<CardDefId>>,
    CardDefId,
) {
    opening_permanent_fixture_with("Savannah Lions")
}

fn opening_permanent_fixture_with(
    name: &str,
) -> (
    MagicEngine,
    CardPack,
    BTreeMap<PlayerId, Vec<CardDefId>>,
    CardDefId,
) {
    let pack = CardPack::from_artifact(include_bytes!(concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/../../fixtures/cardpacks/unlimited-playtest.vzc"
    )))
    .expect("pack");
    let forest = pack.id_for_name("Forest").expect("forest");
    let mountain = pack.id_for_name("Mountain").expect("mountain");
    let lion = pack.id_for_name(name).expect("opening creature");
    let players = [PlayerId(1), PlayerId(2)];
    let decks = BTreeMap::from([
        (players[0], vec![forest; 5]),
        (players[1], vec![mountain; 5]),
    ]);
    let engine = MagicEngine::new_shuffled_pinned_scenario(
        MatchId([95; 16]),
        [96; 32],
        pack.clone(),
        crate::PinnedMatchDecks {
            main: [
                (players[0], vec![forest; 5]),
                (players[1], vec![mountain; 5]),
            ],
            sideboards: [(players[0], vec![]), (players[1], vec![])],
        },
        &crate::PinnedMatchScenario {
            opening_ante: None,
            opening_hand: 2,
            starting_life: [20; 2],
            ante: false,
            opening_permanents: vec![
                crate::PinnedOpeningPermanent {
                    player: players[0],
                    definition: forest,
                },
                crate::PinnedOpeningPermanent {
                    player: players[1],
                    definition: lion,
                },
            ],
        },
        Hash256([97; 32]),
    )
    .expect("scenario");
    (engine, pack, decks, lion)
}

fn assert_scenario_root_continues(root: &MagicEngine) {
    let mut root = root.clone();
    let action = root
        .semantic_legal_actions(1024)
        .expect("scenario root offers actions")
        .actions
        .into_iter()
        .find(|action| {
            matches!(
                action.kind,
                SimulationActionKind::Pass | SimulationActionKind::Keep
            )
        })
        .expect("scenario root can advance");
    let (meta, command) = root
        .semantic_dispatch(
            &action,
            ActorId(u64::from(action.player.0)),
            ClientCommandId(2000),
        )
        .expect("dispatch scenario continuation");
    assert!(matches!(
        root.submit(meta, command),
        MagicOutcome::Committed(_)
    ));
    let mut projection = ViewerProjection::for_player_view(PlayerId(1), 7);
    player_view(&root, &mut projection).expect("scenario view after continuation");
    assert_eq!(
        root.adventure_ownership()
            .expect("continued scenario keeps original inventory")
            .original_deck
            .len(),
        10,
    );
}

#[test]
fn graph_and_ui_share_live_object_handles() {
    let mut engine = fixture();
    let action = engine
        .semantic_legal_actions(1024)
        .unwrap()
        .actions
        .into_iter()
        .find(|action| matches!(action.kind, SimulationActionKind::PlayLand(_)))
        .expect("land offer");
    let (meta, command) = engine
        .semantic_dispatch(&action, ActorId(1), ClientCommandId(1))
        .unwrap();
    assert!(matches!(
        engine.submit(meta, command),
        MagicOutcome::Committed(_)
    ));
    assert!(engine.semantic_reference_graph(PlayerId(1)).is_ok());

    let mut projection = ViewerProjection::for_player_view(PlayerId(1), 7);
    let player = player_view(&engine, &mut projection).unwrap();
    assert_eq!(player.projection_epoch(), projection.epoch());
    assert_eq!(player.match_id(), engine.match_id());
    assert_eq!(player.view().viewer, player.recipient().graph().viewer);
    let battlefield = &player.view().battlefield;
    let graph = &player.recipient().graph().battlefield;
    assert_eq!(battlefield.len(), 1);
    assert_eq!(graph.len(), 1);
    assert_eq!(battlefield[0].handle, graph[0].handle.0);
    let from_view = player.evaluation_observation().expect("evaluation facts");
    let from_engine = engine.evaluation_observation(PlayerId(1));
    assert_eq!(from_view.opening_hands, from_engine.opening_hands);
    assert_eq!(from_view.permanents, from_engine.permanents);
    assert_eq!(from_view.floating_mana, from_engine.floating_mana);
    let encoder = crate::bot_search::features::Encoder::new(engine.card_pack());
    let mut live_slots = encoder.slots(&from_engine, PlayerId(1));
    let mut view_slots = encoder
        .slots_from_player_view(&player, PlayerId(1))
        .expect("view features");
    live_slots.sort_unstable();
    view_slots.sort_unstable();
    assert_eq!(view_slots, live_slots);
    let recipe = &player.text_recipes()[&battlefield[0].handle];
    let renderer = RulesTextRenderer::new(engine.card_pack().catalog(), ReminderPolicy::None);
    let rendered_text = renderer.render_current(
        recipe.effective_name,
        &recipe
            .abilities
            .iter()
            .map(|item| item.ability)
            .collect::<Vec<_>>(),
        &recipe
            .keywords
            .iter()
            .map(|item| item.keyword)
            .collect::<Vec<_>>(),
        &recipe.substitutions,
    );
    let text = |blocks: &[vizier_content_magic::RulesTextBlock]| {
        blocks
            .iter()
            .map(|block| {
                block
                    .tokens
                    .iter()
                    .map(|token| token.plain_text(engine.card_pack().catalog()).unwrap())
                    .collect::<String>()
            })
            .collect::<Vec<_>>()
    };
    let detail = player
        .view()
        .permanent_details
        .iter()
        .find(|detail| detail.handle == battlefield[0].handle)
        .unwrap();
    assert!(detail.rules_text.is_empty());
    assert!(!detail.rules_text_complete);
    let legacy = engine.project(PlayerId(1));
    let projected = legacy
        .permanent_details
        .first()
        .unwrap()
        .rules_text
        .iter()
        .map(|block| {
            block
                .tokens
                .iter()
                .map(|token| token.text.as_str())
                .collect::<String>()
        })
        .collect::<Vec<_>>();
    assert!(rendered_text.is_complete());
    assert_eq!(text(&rendered_text.blocks), projected);

    let land = engine
        .card_pack()
        .id_for_oracle("a3fb7228-e76b-4e96-a40e-20b5fed75685")
        .unwrap();
    let decks = BTreeMap::from([(PlayerId(1), vec![land; 3]), (PlayerId(2), vec![land; 3])]);
    let recipient = player.recipient();
    let hypothesis = sample_root_hypothesis(
        engine.card_pack(),
        recipient.graph(),
        recipient.knowledge(),
        recipient.rights(),
        &decks,
        [4; 32],
    )
    .unwrap();
    let (root, bindings) = MagicEngine::from_semantic_graph_with_bindings(
        MatchId([73; 16]),
        [4; 32],
        engine.card_pack().clone(),
        recipient.graph(),
        &hypothesis,
    )
    .unwrap();
    let root_object = bindings[&AnalysisHandle(battlefield[0].handle)];
    assert_eq!(root.card_definition(root_object), Some(land));
    let mut root_projection = ViewerProjection::for_player_view(PlayerId(1), 7);
    let root_view = player_view(&root, &mut root_projection).expect("reconstructed player view");
    let root_slots = encoder
        .slots_from_player_view(&root_view, PlayerId(1))
        .expect("reconstructed view features");
    assert_eq!(view_slots, root_slots, "reconstruction keeps bot features");
}

#[test]
fn trigger_order_uses_typed_text_in_the_player_view() {
    let engine = crate::game::tests::trigger_order::prepared_for_recipient_root(400);
    let viewer = PlayerId(1);
    let mut projection = ViewerProjection::for_player_view(viewer, 7);
    let player = player_view(&engine, &mut projection).expect("trigger-order player view");
    let order = player.view().trigger_order.as_ref().expect("trigger order");
    let legacy = engine.project(viewer).trigger_order.expect("legacy text");
    assert_eq!(order.candidates.len(), 2);
    assert_eq!(player.trigger_text_recipes().len(), 2);
    let renderer = RulesTextRenderer::new(engine.card_pack().catalog(), ReminderPolicy::None);
    for candidate in &order.candidates {
        assert!(candidate.rules_text.is_empty());
        assert!(!candidate.rules_text_complete);
        let recipe = &player.trigger_text_recipes()[&candidate.id];
        assert_eq!(recipe.abilities.len(), 1);
        assert_eq!(Some(recipe.abilities[0].ability), candidate.ability);
        let blocks = renderer.render_current(
            recipe.effective_name,
            &[candidate.ability.expect("card trigger definition")],
            &[],
            &recipe.substitutions,
        );
        assert!(blocks.is_complete());
        let expected = legacy
            .candidates
            .iter()
            .find(|item| item.id == candidate.id)
            .expect("legacy candidate");
        let (formatted, complete) = recipe.render_with(
            engine.card_pack().catalog(),
            engine.card_pack().canonical_hash(),
            &mut vizier_content_magic::RulesTextCache::default(),
        );
        assert!(complete);
        assert_eq!(
            formatted, expected.rules_text,
            "client formats the exact trigger blocks"
        );
        let text = |blocks: &[vizier_content_magic::RulesTextBlock]| {
            blocks
                .iter()
                .map(|block| {
                    block
                        .tokens
                        .iter()
                        .map(|token| token.plain_text(engine.card_pack().catalog()).unwrap())
                        .collect::<String>()
                })
                .collect::<Vec<_>>()
        };
        let legacy_text = expected
            .rules_text
            .iter()
            .map(|block| {
                block
                    .tokens
                    .iter()
                    .map(|token| token.text.as_str())
                    .collect::<String>()
            })
            .collect::<Vec<_>>();
        assert_eq!(text(&blocks.blocks), legacy_text);
    }
    let mut missing = player.trigger_text_recipes().clone();
    missing.remove(&order.candidates[0].id);
    assert_eq!(
        PlayerView::from_parts(
            engine.card_pack(),
            player.match_id(),
            player.projection_epoch(),
            player.view().clone(),
            player.recipient().clone(),
            (player.text_recipes().clone(), missing),
            player.decision_parent(),
        ),
        Err(PlayerViewError::TriggerTextRecipe(0)),
    );
    let mut rebound = player.view().clone();
    rebound.trigger_order.as_mut().unwrap().candidates[0].id = 99;
    assert_eq!(
        bindings::validate(&rebound, player.recipient().graph()),
        Err(PlayerViewError::InconsistentFact(
            "decision.trigger_order.options"
        ))
    );
    let mut later_group = player.recipient().graph().clone();
    {
        let pending = later_group.pending_trigger_order.as_mut().unwrap();
        let mut later = pending.queued[0].clone();
        let crate::SemanticQueuedTrigger::Card { announcement, .. } = &mut later else {
            panic!("card trigger")
        };
        announcement.controller = PlayerId(2);
        pending.queued.push(later);
    }
    assert_eq!(bindings::validate(player.view(), &later_group), Ok(()));
    let crate::SemanticQueuedTrigger::Card { announcement, .. } =
        &mut later_group.pending_trigger_order.as_mut().unwrap().queued[2]
    else {
        panic!("card trigger")
    };
    announcement.controller = viewer;
    assert_eq!(
        bindings::validate(player.view(), &later_group),
        Err(PlayerViewError::InconsistentFact(
            "decision.trigger_order.options"
        ))
    );
}

#[test]
fn text_word_choice_is_private_and_bound_to_its_target() {
    let mut engine = crate::game::tests::text_words::engine();
    let mut command = 1;
    crate::game::tests::text_words::suspend_color_setter_shift(&mut engine, &mut command);
    let mut projection = ViewerProjection::for_player_view(PlayerId(1), 7);
    let player = player_view(&engine, &mut projection).expect("chooser text-word view");
    let graph = player.recipient().graph();
    let decision = player.view().text_word.as_ref().expect("text-word choice");
    assert_eq!(
        decision.target,
        graph
            .pending_text_word
            .as_ref()
            .expect("continuation")
            .target
            .0
    );
    let other = player
        .view()
        .battlefield
        .iter()
        .find(|card| card.handle != decision.target)
        .expect("different visible object")
        .handle;
    let mut rebound = player.view().clone();
    rebound.text_word.as_mut().unwrap().target = other;
    assert_eq!(
        PlayerView::from_parts(
            engine.card_pack(),
            player.match_id(),
            player.projection_epoch(),
            rebound,
            player.recipient().clone(),
            (
                player.text_recipes().clone(),
                player.trigger_text_recipes().clone(),
            ),
            player.decision_parent(),
        ),
        Err(PlayerViewError::InconsistentFact(
            "decision.text_word.options"
        ))
    );
    let mut wrong_kind = graph.clone();
    let pending = wrong_kind.pending_text_word.take().unwrap();
    wrong_kind.pending_tap_state = Some(crate::SemanticPendingTapState {
        subject: pending.subject,
        command_player: pending.command_player,
        decision_player: pending.decision_player,
        target: pending.target,
    });
    assert_eq!(
        bindings::validate(player.view(), &wrong_kind),
        Err(PlayerViewError::InconsistentFact("decision.continuation"))
    );
    let mut missing = player.view().clone();
    missing.text_word = None;
    assert_eq!(
        bindings::validate(&missing, graph),
        Err(PlayerViewError::InconsistentFact("decision.continuation"))
    );
    assert!(engine.project(PlayerId(2)).text_word.is_none());
    let mut opponent_projection = ViewerProjection::for_player_view(PlayerId(2), 7);
    let opponent = player_view(&engine, &mut opponent_projection).expect("opponent player view");
    assert!(opponent.view().text_word.is_none());
    assert!(opponent.recipient().graph().pending_text_word.is_none());
}

#[test]
fn optional_untap_choice_is_bound_to_its_target() {
    let engine =
        crate::game::combat_tests::time_vault::continuation::prepared_optional_for_recipient_root(
            false, false,
        );
    let mut projection = ViewerProjection::for_player_view(PlayerId(2), 7);
    let player = player_view(&engine, &mut projection).expect("optional untap view");
    let decision = player
        .view()
        .tap_state
        .as_ref()
        .expect("optional untap choice");
    assert!(!decision.cancelable);
    assert_eq!(
        decision.target,
        player
            .recipient()
            .graph()
            .pending_optional_untap
            .as_ref()
            .expect("continuation")
            .target
            .0
    );
    let mut changed = player.view().clone();
    changed.tap_state.as_mut().unwrap().cancelable = true;
    assert_eq!(
        PlayerView::from_parts(
            engine.card_pack(),
            player.match_id(),
            player.projection_epoch(),
            changed,
            player.recipient().clone(),
            (
                player.text_recipes().clone(),
                player.trigger_text_recipes().clone(),
            ),
            player.decision_parent(),
        ),
        Err(PlayerViewError::InconsistentFact(
            "decision.tap_state.options"
        ))
    );
}

#[test]
fn opening_permanents_build_a_root_with_setup_provenance() {
    let (engine, pack, decks, lion) = opening_permanent_fixture();
    let players = [PlayerId(1), PlayerId(2)];
    let mut projection = ViewerProjection::for_player_view(players[0], 7);
    let view = player_view(&engine, &mut projection).expect("player view");
    assert_eq!(view.view().battlefield.len(), 2);
    let recipient = view.recipient();
    let hypothesis = sample_root_hypothesis(
        &pack,
        recipient.graph(),
        recipient.knowledge(),
        recipient.rights(),
        &decks,
        [98; 32],
    )
    .expect("setup copies augment the candidate deck");
    let (root, bindings) = MagicEngine::from_semantic_graph_with_bindings(
        MatchId([99; 16]),
        [98; 32],
        pack.clone(),
        recipient.graph(),
        &hypothesis,
    )
    .expect("opening scenario root");
    assert_eq!(
        root.adventure_ownership()
            .expect("scenario root keeps original inventory")
            .original_deck
            .len(),
        10,
    );
    for card in &recipient.graph().scenario_cards {
        let handle = card.handle.expect("opening permanent visible");
        let object = bindings[&handle];
        assert_eq!(root.card_definition(object), Some(card.definition));
        assert_eq!(root.scenario_presentation_origin(object), Some(card.slot));
    }
    let mut root_projection = ViewerProjection::for_player_view(players[0], 7);
    let root_view = player_view(&root, &mut root_projection).expect("re-export root");
    assert_eq!(
        root_view.recipient().graph().scenario_cards,
        recipient.graph().scenario_cards
    );
    assert_eq!(root_view.recipient().graph(), recipient.graph());
    assert_scenario_root_continues(&root);

    let mut hidden = engine.clone();
    let mut moved = engine;
    move_opening_lion(&mut moved, lion, crate::state::ZoneKind::Graveyard, 1000);
    let mut moved_projection = ViewerProjection::for_player_view(players[0], 7);
    let moved_view = player_view(&moved, &mut moved_projection).expect("moved view");
    let moved_recipient = moved_view.recipient();
    let moved_hypothesis = sample_root_hypothesis(
        &pack,
        moved_recipient.graph(),
        moved_recipient.knowledge(),
        moved_recipient.rights(),
        &decks,
        [100; 32],
    )
    .expect("moved setup copy samples");
    let (moved_root, moved_bindings) = MagicEngine::from_semantic_graph_with_bindings(
        MatchId([100; 16]),
        [100; 32],
        pack,
        moved_recipient.graph(),
        &moved_hypothesis,
    )
    .expect("moved setup root");
    let lion_slot = moved_recipient
        .graph()
        .scenario_cards
        .iter()
        .find(|card| card.definition == lion)
        .expect("lion setup slot");
    let lion_handle = lion_slot.handle.expect("public moved lion");
    assert_eq!(
        moved_root.scenario_presentation_origin(moved_bindings[&lion_handle]),
        Some(lion_slot.slot)
    );
    let mut moved_root_projection = ViewerProjection::for_player_view(players[0], 7);
    let moved_root_view =
        player_view(&moved_root, &mut moved_root_projection).expect("re-export moved root");
    assert_eq!(
        moved_root_view.recipient().graph().scenario_cards,
        moved_recipient.graph().scenario_cards
    );
    assert_eq!(moved_root_view.recipient().graph(), moved_recipient.graph());
    assert_scenario_root_continues(&moved_root);
    assert_eq!(
        moved_root
            .adventure_ownership()
            .expect("moved scenario keeps original inventory")
            .original_deck
            .len(),
        10,
    );

    move_opening_lion(&mut hidden, lion, crate::state::ZoneKind::Library, 1001);
    let mut hidden_projection = ViewerProjection::for_player_view(players[0], 7);
    let hidden_view = player_view(&hidden, &mut hidden_projection).expect("hidden view");
    let hidden_recipient = hidden_view.recipient();
    assert_eq!(
        hidden_recipient
            .graph()
            .scenario_cards
            .iter()
            .find(|card| card.definition == lion)
            .expect("hidden scenario card")
            .handle,
        None,
    );
    let hidden_hypothesis = sample_root_hypothesis(
        hidden.card_pack(),
        hidden_recipient.graph(),
        hidden_recipient.knowledge(),
        hidden_recipient.rights(),
        &decks,
        [101; 32],
    )
    .expect("concealed setup copy samples");
    let (mut hidden_root, _) = MagicEngine::from_semantic_graph_with_bindings(
        MatchId([101; 16]),
        [101; 32],
        hidden.card_pack().clone(),
        hidden_recipient.graph(),
        &hidden_hypothesis,
    )
    .expect("concealed setup root");
    let hidden_lion = [
        crate::state::ZoneKind::Library,
        crate::state::ZoneKind::Hand,
    ]
    .into_iter()
    .flat_map(|zone| hidden_root.objects_in(hidden_root.location(zone, Some(players[1]))))
    .copied()
    .find(|object| hidden_root.card_definition(*object) == Some(lion))
    .expect("sampled setup lion in a hidden zone");
    assert_eq!(
        hidden_root.scenario_presentation_origin(hidden_lion),
        Some(1)
    );
    let mut hidden_root_projection = ViewerProjection::for_player_view(players[0], 7);
    let hidden_root_view =
        player_view(&hidden_root, &mut hidden_root_projection).expect("re-export concealed root");
    assert_eq!(
        hidden_root_view.recipient().graph().scenario_cards,
        hidden_recipient.graph().scenario_cards
    );
    assert_eq!(
        hidden_root_view.recipient().graph(),
        hidden_recipient.graph()
    );
    assert_scenario_root_continues(&hidden_root);
    assert_eq!(
        hidden_root
            .adventure_ownership()
            .expect("concealed scenario keeps original inventory")
            .original_deck
            .len(),
        10,
    );
    let shuffle = crate::game::shuffle::library_event(&hidden_root.state, players[1])
        .expect("opponent library shuffle");
    let meta = MagicCommandMeta {
        match_id: hidden_root.match_id(),
        command_id: ClientCommandId(1002),
        actor: ActorId(1),
        player: players[0],
        base_revision: hidden_root.state.revision,
        origin: CommandOrigin::System,
    };
    assert!(matches!(
        hidden_root.commit(
            meta,
            crate::state::RulesSource::Rule(crate::state::RuleTag(104)),
            vec![shuffle],
        ),
        MagicOutcome::Committed(_)
    ));
    assert_eq!(
        hidden_root
            .adventure_ownership()
            .expect("shuffled scenario keeps original inventory")
            .original_deck
            .len(),
        10,
    );
    let mut shuffled_projection = ViewerProjection::for_player_view(players[0], 7);
    let shuffled_view =
        player_view(&hidden_root, &mut shuffled_projection).expect("shuffled scenario view");
    assert_eq!(
        shuffled_view.recipient().graph().scenario_cards,
        hidden_recipient.graph().scenario_cards,
    );
}

#[test]
fn bot_features_ignore_battlefield_allocator_order() {
    use crate::game::test_support::{BEARS, CARDS, object_in, setup_battlefield_with_pack};

    const COLOSSUS: &str = "00000000-0000-4000-8000-000000000017";
    let pack = CardPack::from_json_lines(CARDS).expect("card pack");
    let make = |first: &[&'static str]| {
        setup_battlefield_with_pack(MatchId([71; 16]), pack.clone(), first, &[]).0
    };
    let left = make(&[BEARS, COLOSSUS]);
    let right = make(&[COLOSSUS, BEARS]);
    let left_ids = [
        object_in(&left, None, ZoneKind::Battlefield, BEARS),
        object_in(&left, None, ZoneKind::Battlefield, COLOSSUS),
    ];
    let right_ids = [
        object_in(&right, None, ZoneKind::Battlefield, BEARS),
        object_in(&right, None, ZoneKind::Battlefield, COLOSSUS),
    ];
    assert_ne!(left_ids, right_ids, "the card objects use different slots");
    let encoder = crate::bot_search::features::Encoder::new(&pack);
    let slots = |engine: &MagicEngine| {
        let mut projection = ViewerProjection::for_player_view(PlayerId(1), 7);
        let view = player_view(engine, &mut projection).expect("player view");
        let slots = encoder
            .slots_from_player_view(&view, PlayerId(1))
            .expect("bot features");
        assert!(slots.windows(2).all(|pair| pair[0] <= pair[1]));
        let keys = encoder
            .keys_from_player_view(&view, PlayerId(1))
            .expect("described bot features");
        assert_eq!(keys.iter().map(|key| key.slot()).collect::<Vec<_>>(), slots);
        assert!(
            keys.windows(2)
                .all(|pair| { pair[0].slot() != pair[1].slot() || pair[0] <= pair[1] })
        );
        slots
    };
    assert_eq!(slots(&left), slots(&right));
}

#[test]
fn bot_features_ignore_view_epoch_and_hidden_opponent_cards() {
    let pack = CardPack::from_json_lines(include_str!(concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/../../fixtures/analysis/generic-decisions.jsonl"
    )))
    .unwrap();
    let land = pack
        .id_for_oracle("a3fb7228-e76b-4e96-a40e-20b5fed75685")
        .unwrap();
    let fireball = pack
        .id_for_oracle("aa7714b0-2bfb-458a-8ebf-37ec2c53383e")
        .unwrap();
    let make = |opponent| {
        MagicEngine::new_with_opening_hands(
            MatchId([72; 16]),
            [72; 32],
            pack.clone(),
            [
                (PlayerId(1), vec![land; 3]),
                (PlayerId(2), vec![opponent; 3]),
            ],
            2,
        )
        .unwrap()
    };
    let left = make(land);
    let right = make(fireball);
    let encoder = crate::bot_search::features::Encoder::new(&pack);
    let view = |engine: &MagicEngine, epoch| {
        let mut projection = ViewerProjection::for_player_view(PlayerId(1), epoch);
        player_view(engine, &mut projection).unwrap()
    };
    let a = view(&left, 7);
    let b = view(&left, 99);
    let private_twin = view(&right, 7);
    let slots = |view: &PlayerView| encoder.slots_from_player_view(view, PlayerId(1)).unwrap();
    assert_eq!(slots(&a), slots(&b), "view epoch is not a feature");
    assert_eq!(
        slots(&a),
        slots(&private_twin),
        "unrevealed opponent cards are not features"
    );
    assert!(
        encoder.slots_from_player_view(&a, PlayerId(2)).is_err(),
        "a recipient view cannot be scored as the other seat"
    );
}

#[test]
fn nonacting_player_features_match_the_reduced_evaluation_projection() {
    let engine = fixture();
    let viewer = PlayerId(2);
    let mut projection = ViewerProjection::for_player_view(viewer, 7);
    let view = player_view(&engine, &mut projection).expect("nonacting player view");
    let encoder = crate::bot_search::features::Encoder::new(engine.card_pack());
    let mut from_view = encoder
        .slots_from_player_view(&view, viewer)
        .expect("nonacting view features");
    let mut from_engine = encoder.slots(&engine.evaluation_observation(viewer), viewer);
    from_view.sort_unstable();
    from_engine.sort_unstable();
    assert_eq!(from_view, from_engine);
}

#[test]
fn disclosed_opponent_composition_uses_the_played_evaluators_context() {
    use crate::bot_search::features::Encoder;
    use crate::bot_search::{BotMatchContext, CompositionSummary, DeckDisclosure};

    let engine = fixture();
    let pack = engine.card_pack();
    let land = pack
        .id_for_oracle("a3fb7228-e76b-4e96-a40e-20b5fed75685")
        .unwrap();
    let opponent_deck = vec![land; 3];
    let context = BotMatchContext::new(
        pack,
        BTreeMap::from([
            (PlayerId(1), DeckDisclosure::Exact(vec![land; 3])),
            (PlayerId(2), DeckDisclosure::Exact(opponent_deck.clone())),
        ]),
    )
    .unwrap()
    .with_format_policy_hash(Hash256::ZERO);
    let mut projection = ViewerProjection::for_player_view(PlayerId(1), 7);
    let view = player_view(&engine, &mut projection)
        .unwrap()
        .with_deck_context(pack, context)
        .unwrap();
    let actual = Encoder::for_player_view(pack, &view)
        .unwrap()
        .slots_from_player_view(&view, PlayerId(1))
        .unwrap();
    let mut expected = Encoder::new(pack)
        .with_pool(CompositionSummary::of_pool(pack))
        .against(CompositionSummary::of_deck(pack, &opponent_deck))
        .slots(&engine.evaluation_observation(PlayerId(1)), PlayerId(1));
    expected.sort_unstable();
    assert_eq!(actual, expected);
}

#[test]
fn duplicate_cards_in_own_hand_keep_distinct_live_handles() {
    let engine = fixture();
    let mut projection = ViewerProjection::for_player_view(PlayerId(1), 8);
    let player = player_view(&engine, &mut projection).unwrap();
    let hand = player
        .view()
        .zones
        .iter()
        .find(|zone| zone.kind == ZoneKind::Hand && zone.owner == Some(PlayerId(1)))
        .unwrap();
    let graph_hand = &player.recipient().graph().recipient_hand;
    assert_eq!(hand.cards.len(), 2);
    assert_eq!(graph_hand.len(), 2);
    for visible in &hand.cards {
        let semantic = graph_hand
            .iter()
            .find(|card| card.handle.0 == visible.handle)
            .expect("graph hand handle");
        assert_eq!(visible.definition, semantic.definition);
    }
    assert_ne!(graph_hand[0].handle, graph_hand[1].handle);
    assert_eq!(graph_hand[0].definition, graph_hand[1].definition);

    let land = graph_hand[0].definition;
    let decks = BTreeMap::from([(PlayerId(1), vec![land; 3]), (PlayerId(2), vec![land; 3])]);
    let recipient = player.recipient();
    let hypothesis = sample_root_hypothesis(
        engine.card_pack(),
        recipient.graph(),
        recipient.knowledge(),
        recipient.rights(),
        &decks,
        [5; 32],
    )
    .unwrap();
    let (root, bindings) = MagicEngine::from_semantic_graph_with_bindings(
        MatchId([74; 16]),
        [5; 32],
        engine.card_pack().clone(),
        recipient.graph(),
        &hypothesis,
    )
    .unwrap();
    let first = bindings[&graph_hand[0].handle];
    let second = bindings[&graph_hand[1].handle];
    assert_ne!(first, second);
    assert_eq!(root.card_definition(first), Some(land));
    assert_eq!(root.card_definition(second), Some(land));
}

#[test]
fn own_hand_presentation_order_is_not_a_graph_fact() {
    let engine = fixture();
    let mut projection = ViewerProjection::for_player_view(PlayerId(1), 82);
    let player = player_view(&engine, &mut projection).unwrap();
    let graph = player.recipient().graph();
    assert!(
        graph
            .recipient_hand
            .windows(2)
            .all(|pair| pair[0].handle < pair[1].handle)
    );

    let mut view = player.view().clone();
    let hand = view
        .zones
        .iter_mut()
        .find(|zone| zone.kind == ZoneKind::Hand && zone.owner == Some(PlayerId(1)))
        .expect("own hand");
    hand.cards.reverse();
    let owner = view
        .players
        .iter_mut()
        .find(|player| player.id == PlayerId(1))
        .expect("owner");
    owner.hand = hand.cards.clone();
    assert!(bindings::validate(&view, graph).is_ok());

    view.zones
        .iter_mut()
        .find(|zone| zone.kind == ZoneKind::Hand && zone.owner == Some(PlayerId(1)))
        .expect("own hand")
        .cards[0]
        .handle = u64::MAX;
    assert_eq!(
        bindings::validate(&view, graph),
        Err(PlayerViewError::UnboundHandle(u64::MAX))
    );
}

#[test]
fn checkpoint_rejects_aliased_or_missing_own_hand_handles() {
    let engine = fixture();
    let mut projection = ViewerProjection::for_player_view(PlayerId(1), 9);
    let player = player_view(&engine, &mut projection).unwrap();
    let recipient = player.recipient();
    let check = |graph| {
        RecipientCheckpoint::new(
            recipient.knowledge().clone(),
            graph,
            recipient.rights().clone(),
        )
    };

    let mut aliased = recipient.graph().clone();
    aliased.recipient_hand[1].handle = aliased.recipient_hand[0].handle;
    assert_eq!(check(aliased), Err(RecipientCheckpointError::Hand));

    let mut missing = recipient.graph().clone();
    missing.recipient_hand.pop();
    assert_eq!(check(missing), Err(RecipientCheckpointError::Hand));

    let mut unordered = recipient.graph().clone();
    unordered.recipient_hand.reverse();
    assert_eq!(check(unordered), Err(RecipientCheckpointError::Hand));
}

#[test]
fn player_view_rejects_an_offer_without_a_graph_identity() {
    let engine = fixture();
    let mut projection = ViewerProjection::for_player_view(PlayerId(1), 10);
    let player = player_view(&engine, &mut projection).unwrap();
    let mut view = player.view().clone();
    let offer = view
        .actions
        .iter_mut()
        .find(|offer| offer.source.is_some())
        .expect("an offer with a card source");
    offer.source = Some(u64::MAX);
    assert_eq!(
        bindings::validate(&view, player.recipient().graph()),
        Err(PlayerViewError::UnboundHandle(u64::MAX))
    );
    let mut graph = player.recipient().graph().clone();
    graph.rules_history.push(crate::state::HistoryFact {
        flow: (),
        turn: graph.history.current_turn,
        span: crate::state::HistorySpan::Turn,
        kind: crate::state::HistoryFactKind::Drew {
            player: PlayerId(1),
            card: Some(crate::SemanticObjectReference::Present(AnalysisHandle(
                u64::MAX,
            ))),
            ordinal: 1,
        },
    });
    assert_eq!(
        bindings::validate(player.view(), &graph),
        Err(PlayerViewError::InconsistentFact("history.graph_reference"))
    );
}

#[test]
fn player_view_rejects_conflicting_bot_player_facts() {
    let engine = fixture();
    let mut projection = ViewerProjection::for_player_view(PlayerId(1), 11);
    let player = player_view(&engine, &mut projection).unwrap();
    let graph = player.recipient().graph();

    let mut view = player.view().clone();
    view.players[0].life += 1;
    assert_eq!(
        bindings::validate(&view, graph),
        Err(PlayerViewError::InconsistentFact("player.life"))
    );

    let mut view = player.view().clone();
    view.players[0].mana.colorless += 1;
    assert_eq!(
        bindings::validate(&view, graph),
        Err(PlayerViewError::InconsistentFact("player.mana"))
    );

    let mut view = player.view().clone();
    view.players[1].id = view.players[0].id;
    assert_eq!(
        bindings::validate(&view, graph),
        Err(PlayerViewError::InconsistentFact("player.topology"))
    );

    let mut view = player.view().clone();
    view.turn.ordinal += 1;
    assert_eq!(
        bindings::validate(&view, graph),
        Err(PlayerViewError::InconsistentFact("turn.state"))
    );

    let mut view = player.view().clone();
    view.priority.stack_size += 1;
    assert_eq!(
        bindings::validate(&view, graph),
        Err(PlayerViewError::InconsistentFact("priority.state"))
    );
}

#[test]
fn player_view_rejects_a_card_offer_rebound_to_a_public_zone() {
    let mut engine = fixture();
    let card = engine.objects_in(engine.location(ZoneKind::Hand, Some(PlayerId(1))))[0];
    crate::game::test_support::move_to_zone(
        &mut engine,
        card,
        ZoneKind::Graveyard,
        Some(PlayerId(1)),
        crate::state::ObjectRole::ZoneCard,
        22,
    );
    let mut projection = ViewerProjection::for_player_view(PlayerId(1), 16);
    let original = player_view(&engine, &mut projection).unwrap();
    let graveyard = original
        .view()
        .zones
        .iter()
        .find(|zone| zone.kind == ZoneKind::Graveyard && zone.owner == Some(PlayerId(1)))
        .unwrap();
    let mut view = original.view().clone();
    let offer = view
        .actions
        .iter_mut()
        .find(|offer| offer.kind == crate::VisibleActionKind::PlayLand)
        .expect("play land offer");
    offer.source = Some(graveyard.cards[0].handle);
    assert_eq!(
        bindings::validate_pinned_offers(&view, original.recipient().graph(), engine.card_pack()),
        Err(PlayerViewError::InconsistentFact("offer.card_source"))
    );
    // Changing the action kind cannot turn a bound public card into a
    // graveyard cast permission without matching pinned flashback metadata.
    let offer = view
        .actions
        .iter_mut()
        .find(|offer| offer.kind == crate::VisibleActionKind::PlayLand)
        .unwrap();
    offer.kind = crate::VisibleActionKind::CastSpell;
    assert_eq!(
        bindings::validate_pinned_offers(&view, original.recipient().graph(), engine.card_pack()),
        Err(PlayerViewError::InconsistentFact("offer.card_source"))
    );
}

#[test]
fn player_view_rejects_rebound_hand_and_battlefield_facts() {
    let mut engine = fixture();
    let mut projection = ViewerProjection::for_player_view(PlayerId(1), 12);
    let original = player_view(&engine, &mut projection).unwrap();
    let mut hand = original.view().clone();
    let zone = hand
        .zones
        .iter_mut()
        .find(|zone| zone.kind == ZoneKind::Hand && zone.owner == Some(PlayerId(1)))
        .unwrap();
    zone.cards.swap(0, 1);
    assert_eq!(
        bindings::validate(&hand, original.recipient().graph()),
        Err(PlayerViewError::InconsistentFact("hand.player_cards"))
    );

    let action = engine
        .semantic_legal_actions(1024)
        .unwrap()
        .actions
        .into_iter()
        .find(|action| matches!(action.kind, SimulationActionKind::PlayLand(_)))
        .unwrap();
    let (meta, command) = engine
        .semantic_dispatch(&action, ActorId(1), ClientCommandId(1))
        .unwrap();
    assert!(matches!(
        engine.submit(meta, command),
        MagicOutcome::Committed(_)
    ));
    let mut projection = ViewerProjection::for_player_view(PlayerId(1), 13);
    let original = player_view(&engine, &mut projection).unwrap();
    let mut wrong_mana = original.view().clone();
    let mana_offer = wrong_mana
        .actions
        .iter_mut()
        .find(|offer| offer.kind == crate::VisibleActionKind::ActivateManaAbility)
        .expect("mana offer");
    mana_offer.source = Some(original.recipient().graph().recipient_hand[0].handle.0);
    // A card in hand can be a mana source, so only the pinned card refuses a
    // land whose ability functions on the battlefield (rule 113.6).
    assert_eq!(
        bindings::validate_pinned_offers(
            &wrong_mana,
            original.recipient().graph(),
            engine.card_pack()
        ),
        Err(PlayerViewError::InconsistentFact("offer.mana_source"))
    );
    let mut battlefield = original.view().clone();
    battlefield.battlefield[0].handle = original.recipient().graph().recipient_hand[0].handle.0;
    assert_eq!(
        bindings::validate(&battlefield, original.recipient().graph()),
        Err(PlayerViewError::InconsistentFact("battlefield.card"))
    );
}

#[test]
fn player_view_rejects_rebound_stack_and_graph_aliases() {
    let pack = CardPack::from_json_lines(include_str!(concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/../../fixtures/analysis/generic-decisions.jsonl"
    )))
    .unwrap();
    let card = pack
        .id_for_oracle("00000000-0000-4000-8000-000000000963")
        .unwrap();
    let mut engine = MagicEngine::new_with_opening_hands(
        MatchId([75; 16]),
        [75; 32],
        pack,
        [(PlayerId(1), vec![card; 2]), (PlayerId(2), vec![card; 2])],
        2,
    )
    .unwrap();
    let source = engine.objects_in(engine.location(ZoneKind::Hand, Some(PlayerId(1))))[0];
    let meta = crate::MagicCommandMeta {
        match_id: engine.match_id(),
        command_id: ClientCommandId(1),
        actor: ActorId(1),
        player: PlayerId(1),
        base_revision: engine.state.revision,
        origin: crate::CommandOrigin::Player,
    };
    assert!(matches!(
        engine.submit(meta, crate::MagicCommand::CastSpell { object: source }),
        MagicOutcome::Committed(_)
    ));
    let mut projection = ViewerProjection::for_player_view(PlayerId(1), 14);
    let original = player_view(&engine, &mut projection).unwrap();
    let hand = original.recipient().graph().recipient_hand[0].handle;
    let mut view = original.view().clone();
    view.stack[0].handle = hand.0;
    assert_eq!(
        bindings::validate(&view, original.recipient().graph()),
        Err(PlayerViewError::InconsistentFact("stack.object"))
    );
    let mut graph = original.recipient().graph().clone();
    graph.stack[0].object = hand;
    assert_eq!(
        bindings::validate(original.view(), &graph),
        Err(PlayerViewError::InconsistentFact("graph.identity"))
    );
}

#[test]
fn player_view_rejects_rebound_public_zone_cards() {
    let mut engine = fixture();
    let card = engine.objects_in(engine.location(ZoneKind::Hand, Some(PlayerId(1))))[0];
    crate::game::test_support::move_to_zone(
        &mut engine,
        card,
        ZoneKind::Graveyard,
        Some(PlayerId(1)),
        crate::state::ObjectRole::ZoneCard,
        21,
    );
    let mut projection = ViewerProjection::for_player_view(PlayerId(1), 15);
    let original = player_view(&engine, &mut projection).unwrap();
    let mut wrong_owner = original.view().clone();
    let graveyard = wrong_owner
        .zones
        .iter_mut()
        .find(|zone| zone.kind == ZoneKind::Graveyard && zone.owner == Some(PlayerId(1)))
        .unwrap();
    assert_eq!(graveyard.cards.len(), 1);
    graveyard.cards[0].owner = PlayerId(2);
    assert_eq!(
        bindings::validate(&wrong_owner, original.recipient().graph()),
        Err(PlayerViewError::InconsistentFact("public_zone.card"))
    );
    let mut wrong_location = original.view().clone();
    let graveyard = wrong_location
        .zones
        .iter_mut()
        .find(|zone| zone.kind == ZoneKind::Graveyard && zone.owner == Some(PlayerId(1)))
        .unwrap();
    graveyard.cards[0].handle = original.recipient().graph().recipient_hand[0].handle.0;
    assert_eq!(
        bindings::validate(&wrong_location, original.recipient().graph()),
        Err(PlayerViewError::InconsistentFact("public_zone.extra"))
    );
}

#[test]
fn player_view_rejects_reordered_public_zone_cards() {
    let mut engine = fixture();
    let hand = engine
        .objects_in(engine.location(ZoneKind::Hand, Some(PlayerId(1))))
        .to_vec();
    assert_eq!(hand.len(), 2);
    for (index, card) in hand.into_iter().enumerate() {
        crate::game::test_support::move_to_zone(
            &mut engine,
            card,
            ZoneKind::Graveyard,
            Some(PlayerId(1)),
            crate::state::ObjectRole::ZoneCard,
            25 + u64::try_from(index).expect("two cards"),
        );
    }
    let mut projection = ViewerProjection::for_player_view(PlayerId(1), 16);
    let original = player_view(&engine, &mut projection).unwrap();
    let mut reordered = original.view().clone();
    let graveyard = reordered
        .zones
        .iter_mut()
        .find(|zone| zone.kind == ZoneKind::Graveyard && zone.owner == Some(PlayerId(1)))
        .unwrap();
    assert_eq!(graveyard.cards.len(), 2);
    graveyard.cards.swap(0, 1);
    assert_eq!(
        bindings::validate(&reordered, original.recipient().graph()),
        Err(PlayerViewError::InconsistentFact("public_zone.order"))
    );
}

#[test]
fn player_view_refuses_search_projection_and_wrong_scope() {
    let engine = fixture();
    let mut search = ViewerProjection::for_search(PlayerId(1), 1);
    assert_eq!(
        player_view(&engine, &mut search),
        Err(PlayerViewError::Projection)
    );

    let mut presentation = ViewerProjection::for_player_view(PlayerId(1), 1);
    assert_eq!(
        engine.player_view(&mut presentation, cursor(&engine, PlayerId(2)), |_, _| None),
        Err(PlayerViewError::Scope)
    );

    let mut other_session = cursor(&engine, PlayerId(1));
    other_session = ObservationCursor::new(
        StreamScope {
            session: [77; 16],
            ..other_session.record().scope
        },
        Position {
            sequence: 0,
            digest: Hash256::ZERO,
        },
    )
    .unwrap();
    assert_eq!(
        engine.player_view(&mut presentation, other_session, |_, _| None),
        Err(PlayerViewError::Scope)
    );
}

#[test]
fn imported_choice_must_belong_to_this_recipient_and_be_unique() {
    let engine = fixture();
    let mut projection = ViewerProjection::for_player_view(PlayerId(1), 11);
    let original = player_view(&engine, &mut projection).unwrap();
    let mut wrong = original.view().clone();
    wrong.variable = Some(crate::VisibleVariableDecision {
        id: DecisionId(1),
        revision: wrong.revision,
        subject: PlayerId(2),
        authority: PlayerId(2),
        cancelable: false,
        prompt: String::new(),
        variables: Vec::new(),
    });
    let rebuild = |view| {
        PlayerView::from_parts(
            engine.card_pack(),
            original.match_id(),
            original.projection_epoch(),
            view,
            original.recipient().clone(),
            (
                original.text_recipes().clone(),
                original.trigger_text_recipes().clone(),
            ),
            Some(ClientCommandId(2)),
        )
    };
    assert_eq!(rebuild(wrong.clone()), Err(PlayerViewError::Scope));

    wrong.variable.as_mut().unwrap().authority = PlayerId(1);
    wrong.mode = Some(crate::VisibleModeDecision {
        budget: None,
        allow_repetition: false,
        id: DecisionId(2),
        revision: wrong.revision,
        subject: PlayerId(1),
        authority: PlayerId(1),
        cancelable: false,
        prompt: String::new(),
        minimum: 1,
        maximum: 1,
        modes: Vec::new(),
        labels: BTreeMap::new(),
    });
    assert_eq!(rebuild(wrong), Err(PlayerViewError::Scope));
}

/// A step a seat chose over its player view names the view's handles, and
/// binds through the projection that issued them to the object the view
/// showed under each. A second traversal numbering the same objects is not
/// asked to agree: bot self-play once played a hand card's view handle as
/// whatever the search projection had numbered alike, and the game refused.
#[test]
fn a_view_step_binds_through_the_projection_that_issued_its_handles() {
    let mut engine = fixture();
    let mut projection = ViewerProjection::for_player_view(PlayerId(1), 7);
    let player = player_view(&engine, &mut projection).unwrap();
    let card = player
        .recipient()
        .graph()
        .recipient_hand
        .last()
        .expect("a land in hand")
        .handle;
    let expected = projection.resolve(card.0).expect("the view's hand card");
    let action = crate::SimulationAction {
        player: PlayerId(1),
        kind: SimulationActionKind::PlayLand(card),
    };
    let mut search = ViewerProjection::for_search(PlayerId(1), 1);
    assert_eq!(
        engine.player_view_dispatch(&mut search, &action, ActorId(1), ClientCommandId(1)),
        Err(crate::SimulationError::InvalidAction),
        "only a player view's projection issued these handles"
    );
    let mut foreign = ViewerProjection::for_player_view(PlayerId(2), 7);
    player_view(&engine, &mut foreign).unwrap();
    assert_eq!(
        engine.player_view_dispatch(&mut foreign, &action, ActorId(1), ClientCommandId(1)),
        Err(crate::SimulationError::InvalidAction),
        "another seat cannot bind the acting seat's handles"
    );
    let mut wrong_player = action.clone();
    wrong_player.player = PlayerId(2);
    assert_eq!(
        engine.player_view_dispatch(
            &mut projection,
            &wrong_player,
            ActorId(2),
            ClientCommandId(1)
        ),
        Err(crate::SimulationError::InvalidAction)
    );
    let (meta, command) = engine
        .player_view_dispatch(&mut projection, &action, ActorId(1), ClientCommandId(1))
        .unwrap();
    assert_eq!(command, MagicCommand::PlayLand { object: expected });
    assert!(matches!(
        engine.submit(meta, command),
        MagicOutcome::Committed(_)
    ));
}

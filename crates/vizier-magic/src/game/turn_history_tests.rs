//! What happened earlier in a turn, as the rules read it: facts the state
//! records as they happen, so a position reads the same whatever history it
//! carries.

use super::super::test_support::{
    BEARS, CARDS, declare_attack, object_in, setup_battlefield_with_pack,
};
use super::*;
use crate::CardPack;
use crate::game::evaluator::RuntimeQueries;
use crate::recipient::{CURSOR_SCHEMA, ObservationCursor, Position, StreamScope};
use crate::state::{
    MagicEventKind, ObjectRole, RegionPlacement, RuleTag, RulesSource, ZoneChangeRequest, ZoneKind,
};

const DERVISH: &str = "43f89524-4b22-4707-9aba-6eb4c01d75dc";
const DERVISH_CARD: &str = r#"{"oracle_id":"43f89524-4b22-4707-9aba-6eb4c01d75dc","name":"Whirling Dervish","layout":"normal","mana_cost":"{G}{G}","type_line":"Creature — Human Monk","oracle_text":"Protection from black\nAt the beginning of each end step, if this creature dealt damage to an opponent this turn, put a +1/+1 counter on it.","power":"1","toughness":"1","keywords":["Protection"],"colors":["G"]}"#;

fn plus_one_counters(engine: &MagicEngine, object: ObjectId) -> i64 {
    engine
        .state
        .objects()
        .get(object)
        .and_then(|state| state.counters.get(&crate::game::PLUS_ONE_PLUS_ONE_COUNTER))
        .map_or(0, |count| count.get())
}

#[test]
fn whirling_dervish_grows_only_at_the_end_of_a_turn_it_dealt_damage() {
    let pack = CardPack::from_json_lines(&format!("{CARDS}\n{DERVISH_CARD}")).expect("card pack");
    let (mut engine, _, mut driver, first, _) =
        setup_battlefield_with_pack(MatchId(*b"turn-history-dvs"), pack, &[DERVISH], &[]);
    let dervish = object_in(&engine, None, ZoneKind::Battlefield, DERVISH);
    assert!(first.contains(&dervish));
    declare_attack(&mut engine, &mut driver, dervish);
    driver.finish_turn(&mut engine);
    assert_eq!(engine.player(PlayerId(2)).expect("player").life.get(), 19);
    assert_eq!(plus_one_counters(&engine, dervish), 1, "its own end step");
    // The opponent's turn: the Dervish dealt no damage in it.
    driver.finish_turn(&mut engine);
    assert_eq!(
        plus_one_counters(&engine, dervish),
        1,
        "the opponent's end step"
    );
}

#[test]
fn a_death_is_read_from_the_state_and_only_in_its_turn() {
    crate::game::void_history::tests::nonland_departures_use_event_types_persist_without_journal_and_expire();
    crate::game::void_history::tests::warp_is_recorded_at_cast_before_resolution_and_survives_checkpoint();
    let pack = CardPack::from_json_lines(CARDS).expect("card pack");
    let (mut engine, _, mut driver, first, _) =
        setup_battlefield_with_pack(MatchId(*b"turn-history-die"), pack, &[BEARS], &[]);
    let bear = object_in(&engine, None, ZoneKind::Battlefield, BEARS);
    assert!(first.contains(&bear));
    let graveyard = engine.location(ZoneKind::Graveyard, Some(PlayerId(1)));
    let batch = engine
        .zone_batch(&[ZoneChangeRequest::move_to(
            bear,
            engine.state.active_game_id(),
            graveyard,
            RegionPlacement::Top,
            ObjectRole::ZoneCard,
        )])
        .expect("the bear dies");
    let meta = driver.meta(&engine, PlayerId(1));
    committed(&engine.commit(
        meta,
        RulesSource::Rule(RuleTag(998)),
        vec![MagicEventKind::ZoneChanged(batch)],
    ));
    driver.next_command += 1;
    assert_eq!(engine.rules_query().creatures_died_this_turn(), Some(1));
    // A search drops the history; the state still says what happened.
    engine.batches.clear();
    assert_eq!(engine.rules_query().creatures_died_this_turn(), Some(1));
    driver.finish_turn(&mut engine);
    assert_eq!(engine.rules_query().creatures_died_this_turn(), Some(0));
}

#[test]
fn draws_and_turn_endings_are_read_from_the_state() {
    let pack = CardPack::from_json_lines(CARDS).expect("card pack");
    let (mut engine, _, mut driver, _, _) =
        setup_battlefield_with_pack(MatchId(*b"turn-history-drw"), pack, &[BEARS], &[]);
    let first_turn = engine.active_flow().turn.turn;
    driver.finish_turn(&mut engine);
    // The second player's upkeep passes and they draw for the turn.
    while engine.active_flow().turn.step != Some(crate::state::StepKind::Draw)
        || !matches!(
            engine.active_flow().priority,
            crate::state::PriorityState::Window { .. }
        )
    {
        driver.pass_window(&mut engine);
    }
    // A search drops the history; the state still says what happened.
    engine.batches.clear();
    let query = engine.rules_query();
    assert_eq!(
        crate::game::turn_history::last_completed_turn(query, PlayerId(1)),
        Some(first_turn)
    );
    let drawn = crate::game::turn_history::drawn_this_turn(query, PlayerId(2)).collect::<Vec<_>>();
    assert_eq!(drawn.len(), 1, "{drawn:?}");
    assert_eq!(drawn[0].0, 1, "the first card drawn this turn");
    assert_eq!(
        crate::game::turn_history::last_drawn_this_turn(query, PlayerId(2)),
        Some(drawn[0].1)
    );
    assert_eq!(
        crate::game::turn_history::drawn_this_turn(query, PlayerId(1)).count(),
        0,
        "the first player's draws were last turn's"
    );
    // The public view shows the draw: the drawer the card, the opponent that
    // a card was drawn.
    let drew = |viewer: PlayerId| {
        engine
            .project(viewer)
            .history
            .into_iter()
            .find_map(|fact| match fact.kind {
                crate::state::HistoryFactKind::Drew {
                    player: PlayerId(2),
                    card,
                    ..
                } => Some(card),
                _ => None,
            })
            .expect("the draw is in the view")
    };
    assert!(drew(PlayerId(2)).and_then(|card| card.handle).is_some());
    assert_eq!(drew(PlayerId(1)), None);
    let own_graph = engine
        .semantic_reference_graph(PlayerId(2))
        .expect("drawer graph");
    let own_draw = own_graph
        .rules_history
        .iter()
        .find_map(|fact| match &fact.kind {
            crate::state::HistoryFactKind::Drew {
                player: PlayerId(2),
                card,
                ..
            } => card.as_ref(),
            _ => None,
        });
    assert!(matches!(
        own_draw,
        Some(crate::SemanticObjectReference::Present(handle))
            if own_graph.recipient_hand.iter().any(|card| card.handle == *handle)
    ));
    let root = MagicEngine::from_semantic_graph(
        MatchId([94; 16]),
        [94; 32],
        engine.card_pack().clone(),
        &own_graph,
        &crate::game::test_support::recipient_truth(&engine, &own_graph),
    )
    .expect("recipient root with its own draw history");
    let root_last =
        crate::game::turn_history::last_drawn_this_turn(root.rules_query(), PlayerId(2))
            .expect("last draw remains bound in the root");
    assert_eq!(
        root.card_definition(root_last),
        engine.card_definition(drawn[0].1)
    );
    let opponent_graph = engine
        .semantic_reference_graph(PlayerId(1))
        .expect("opponent graph");
    assert!(opponent_graph.rules_history.iter().any(|fact| matches!(
        fact.kind,
        crate::state::HistoryFactKind::Drew {
            player: PlayerId(2),
            card: None,
            ..
        }
    )));
    assert!(
        engine
            .project(PlayerId(1))
            .history
            .iter()
            .any(|fact| matches!(
                fact.kind,
                crate::state::HistoryFactKind::TurnEnded { player } if player == PlayerId(1)
            ))
    );

    for viewer in [PlayerId(1), PlayerId(2)] {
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
                digest: vizier_core::Hash256::ZERO,
            },
        )
        .expect("history cursor");
        let view = engine
            .player_view(
                &mut crate::ViewerProjection::for_player_view(viewer, 7),
                cursor,
                |player, kind| {
                    Some(crate::SemanticLocation {
                        region: crate::SemanticRegionHandle(
                            u64::from(player.0) * 10 + kind as u64 + 1,
                        ),
                        container: None,
                    })
                },
            )
            .expect("view with retained history");
        assert!(view.view().history.iter().any(|fact| matches!(
            fact.kind,
            crate::state::HistoryFactKind::Drew {
                player: PlayerId(2),
                ..
            }
        )));
        assert!(
            view.recipient()
                .graph()
                .rules_history
                .iter()
                .any(|fact| matches!(
                    fact.kind,
                    crate::state::HistoryFactKind::Drew {
                        player: PlayerId(2),
                        ..
                    }
                ))
        );
        let encoder = crate::bot_search::features::Encoder::new(engine.card_pack());
        let mut from_view = encoder
            .slots_from_player_view(&view, viewer)
            .expect("history view features");
        let mut from_engine = encoder.slots(&engine.evaluation_observation(viewer), viewer);
        from_view.sort_unstable();
        from_engine.sort_unstable();
        assert_eq!(from_view, from_engine);
    }
}

/// Two bears trade in combat, the blocker pumped: each death's snapshot names
/// the other creature, and the blocker's is larger than its card. The history
/// names both, so a recipient's graph carries both snapshots, and its root
/// installs them as recorded rather than as a bare card would leave them.
#[test]
fn a_root_installs_the_deaths_of_the_turn_as_recorded() {
    crate::game::paradox_tests::origin_usage_is_atomic_resets_and_survives_independent_recipient_roots();
    crate::game::infusion::tests::life_gain_history_survives_loss_replay_and_turn_reset();
    crate::game::celebration::tests::entries_survive_departure_and_reset_each_turn();
    crate::game::revolt::tests::departure_control_survives_history_removal_and_turn_reset();
    let pack = CardPack::from_json_lines(CARDS).expect("card pack");
    let (mut engine, _, mut driver, first, second) =
        setup_battlefield_with_pack(MatchId(*b"turn-history-rtd"), pack, &[BEARS], &[BEARS]);
    let (attacker, blocker) = (first[0], second[0]);
    super::super::test_support::change_power_toughness(&mut engine, blocker, 1, 0);
    declare_attack(&mut engine, &mut driver, attacker);
    driver.commit(
        &mut engine,
        PlayerId(2),
        MagicCommand::DeclareBlockers {
            blocks: vec![crate::BlockAssignment { blocker, attacker }],
        },
    );
    while engine.rules_query().creatures_died_this_turn() != Some(2) {
        driver.pass_window(&mut engine);
    }
    for viewer in [PlayerId(1), PlayerId(2)] {
        let graph = engine.semantic_reference_graph(viewer).expect("graph");
        let hypothesis = crate::game::test_support::recipient_truth(&engine, &graph);
        assert!(
            graph
                .snapshots
                .iter()
                .all(|snapshot| !snapshot.relations.is_empty()),
            "each died in combat with the other: {:?}",
            graph.snapshots
        );
        let root = MagicEngine::from_semantic_graph(
            MatchId([95; 16]),
            [95; 32],
            engine.card_pack().clone(),
            &graph,
            &hypothesis,
        )
        .expect("recipient root with the turn's deaths");
        let query = root.rules_query();
        assert_eq!(query.creatures_died_this_turn(), Some(2));
        let arrivals = crate::game::turn_history::death_receipts_this_turn(query)
            .flat_map(|(_, arrivals)| arrivals)
            .collect::<Vec<_>>();
        assert_eq!(arrivals.len(), 2);
        for owner in [PlayerId(1), PlayerId(2)] {
            let [card] = query.objects_in(query.location(ZoneKind::Graveyard, Some(owner))) else {
                panic!("one graveyard card for {owner:?}");
            };
            assert!(arrivals.contains(&&crate::state::ObjectReference::Live(*card)));
        }
        assert_eq!(
            root.semantic_reference_graph(viewer).expect("root graph"),
            graph
        );
        let mut invalid = graph.clone();
        let arrival = crate::SemanticObjectReference::Present(invalid.battlefield[0].handle);
        let arrivals = invalid
            .rules_history
            .iter_mut()
            .find_map(|fact| {
                if let crate::state::HistoryFactKind::Died { arrivals, .. } = &mut fact.kind {
                    Some(arrivals)
                } else {
                    None
                }
            })
            .expect("death receipt");
        arrivals[0] = arrival;
        assert!(matches!(
            MagicEngine::from_semantic_graph(
                MatchId([95; 16]),
                [95; 32],
                engine.card_pack().clone(),
                &invalid,
                &hypothesis,
            ),
            Err(crate::SimulationError::InvalidObservation)
        ));
    }
}

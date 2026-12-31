//! Independent free-for-all roots retain seats, turn order and private zones.
use std::sync::OnceLock;

use super::{projected_view, truth};
use crate::game::test_support::{CARDS, Driver};
use crate::state::{PlayerTopology, SeatId, TeamId, TeamTopology, TopologyDescriptor};
use crate::{CardPack, MagicCommand, MagicEngine, SemanticReferenceGraph, SimulationError};
use vizier_core::{MatchId, PlayerId, ValidateDomain};

fn game(count: usize, twin: bool, teams: bool) -> MagicEngine {
    static PACK: OnceLock<CardPack> = OnceLock::new();
    let pack = PACK
        .get_or_init(|| CardPack::from_json_lines(CARDS).unwrap())
        .clone();
    let ring = [PlayerId(30), PlayerId(5), PlayerId(90), PlayerId(2)];
    let mut topology = TopologyDescriptor::standard_two_player([ring[0], ring[1]], 20.into());
    topology.players = ring[..count]
        .iter()
        .zip([7, 2, 11, 6])
        .enumerate()
        .map(|(index, (player, seat))| PlayerTopology {
            seat: SeatId(seat),
            player: *player,
            starting_life: (25 + i64::try_from(index).unwrap()).into(),
        })
        .collect();
    if teams {
        topology.teams = ring[..count]
            .chunks(2)
            .enumerate()
            .map(|(index, members)| TeamTopology {
                team: TeamId(u32::try_from(index).unwrap()),
                members: members.to_vec(),
                shared_life: None,
            })
            .collect();
    }
    let forest = pack.id_for_name("Forest").unwrap();
    let mountain = pack.id_for_name("Mountain").unwrap();
    let decks = ring[..count]
        .iter()
        .map(|player| {
            let card = if twin && *player != ring[0] {
                mountain
            } else {
                forest
            };
            (*player, vec![card; 10])
        })
        .collect();
    MagicEngine::new_with_topology(MatchId([225; 16]), [226; 32], pack, &topology, decks, 2)
        .unwrap()
}

fn complete(engine: &MagicEngine, graph: &SemanticReferenceGraph) -> MagicEngine {
    let mut hypothesis = truth(engine, graph);
    // Concession moves the sampled cards to their owner's outside-game pool.
    // Its definitions are hypothesis inputs, never public opponent facts.
    for row in &graph.players {
        let mut cards = engine.active_game().players[&row.id]
            .outside_game
            .iter()
            .map(|component| engine.component_definition(*component).unwrap())
            .collect::<Vec<_>>();
        if row.id == graph.viewer {
            cards.sort_unstable();
        }
        hypothesis.outside_game.insert(row.id, cards);
    }
    MagicEngine::from_semantic_graph(
        MatchId([227; 16]),
        [228; 32],
        engine.card_pack().clone(),
        graph,
        &hypothesis,
    )
    .expect("complete free-for-all root")
}

fn payment(engine: &MagicEngine, player: &crate::PlayerView) -> MagicEngine {
    let facts = crate::RecipientPaymentFacts::from_view(
        engine.card_pack(),
        player.recipient().graph(),
        player.recipient().knowledge(),
        player.recipient().rights(),
    )
    .unwrap();
    MagicEngine::from_payment_facts_with_bindings(
        MatchId([227; 16]),
        [228; 32],
        engine.card_pack().clone(),
        player.recipient().graph(),
        &facts,
    )
    .expect("free-for-all payment root")
    .0
}

#[test]
fn multiplayer_roots_preserve_noncanonical_seats_and_ring_for_every_viewer() {
    for count in [3, 4] {
        let engine = game(count, false, false);
        for viewer in engine.active_game().player_ring.to_vec() {
            let player = projected_view(&engine, viewer);
            let graph = player.recipient().graph();
            for candidate in [complete(&engine, graph), payment(&engine, &player)] {
                assert_eq!(
                    candidate.active_game().player_ring,
                    engine.active_game().player_ring
                );
                assert_eq!(candidate.state.participants, engine.state.participants);
                assert_eq!(candidate.active_flow().turn.player.id(), PlayerId(30));
                for row in &graph.players {
                    let actual = &candidate.active_game().players[&row.id];
                    assert_eq!(actual.life, row.life);
                    assert_eq!(actual.starting_life, row.starting_life);
                }
                assert_eq!(
                    candidate
                        .project(viewer)
                        .players
                        .iter()
                        .find(|player| player.id == viewer)
                        .unwrap()
                        .hand,
                    engine
                        .project(viewer)
                        .players
                        .iter()
                        .find(|player| player.id == viewer)
                        .unwrap()
                        .hand,
                );
                candidate.state.validate().unwrap();
            }
            assert_eq!(
                projected_view(&complete(&engine, graph), viewer)
                    .recipient()
                    .graph(),
                graph
            );
        }
    }
}

#[test]
fn multiplayer_graphs_hide_every_opponents_hand_and_library() {
    for count in [3, 4] {
        let engine = game(count, false, false);
        let twin = game(count, true, false);
        let player = projected_view(&engine, PlayerId(30));
        let other = projected_view(&twin, PlayerId(30));
        assert_eq!(
            player, other,
            "no third/fourth-player hidden definitions enter the graph"
        );
        let graph = player.recipient().graph();
        for candidate in [complete(&engine, graph), complete(&twin, graph)] {
            assert_eq!(
                projected_view(&candidate, PlayerId(30)).recipient().graph(),
                graph
            );
        }
        assert!(graph.visible_other_hands.is_empty());
        assert!(graph.visible_library.is_empty());
    }
}

#[test]
fn multiplayer_roots_continue_in_ring_order_after_active_player_concedes() {
    let engine = game(4, false, false);
    let player = projected_view(&engine, PlayerId(30));
    let graph = player.recipient().graph();
    let mut candidates = [
        engine.clone(),
        complete(&engine, graph),
        payment(&engine, &player),
    ];
    for (index, candidate) in candidates.iter_mut().enumerate() {
        let mut driver = Driver::new();
        driver.checkpoint(candidate);
        driver.commit(candidate, PlayerId(30), MagicCommand::Concede);
        assert!(!candidate.participating_players().contains(&PlayerId(30)));
        assert_eq!(
            candidate.active_game().player_ring,
            graph.topology.player_ring
        );
        // Sparse payment roots cannot export sampled private worlds.
        if index == 2 {
            continue;
        }
        for viewer in [PlayerId(5), PlayerId(90), PlayerId(2)] {
            let view = projected_view(candidate, viewer);
            let rebuilt = complete(candidate, view.recipient().graph());
            assert_eq!(
                rebuilt.active_game().player_ring,
                graph.topology.player_ring
            );
            assert!(!rebuilt.participating_players().contains(&PlayerId(30)));
            assert_eq!(
                projected_view(&rebuilt, viewer).recipient().graph(),
                view.recipient().graph()
            );
        }
    }
    for candidate in &mut candidates[..2] {
        let mut driver = Driver::new();
        driver.checkpoint(candidate);
        for _ in 0..60 {
            if candidate.active_flow().turn.player.id() != PlayerId(30) {
                break;
            }
            driver.pass_holder(candidate);
        }
        assert_eq!(candidate.active_flow().turn.player.id(), PlayerId(5));
    }
}

#[test]
fn multiplayer_roots_reject_incomplete_rosters_and_team_profiles() {
    let engine = game(4, false, false);
    let player = projected_view(&engine, PlayerId(30));
    let graph = player.recipient().graph();
    let mut invalid = Vec::new();
    let mut value = graph.clone();
    value.topology.player_ring.pop();
    invalid.push(value);
    let mut value = graph.clone();
    value.topology.player_ring[0] = value.topology.player_ring[1];
    invalid.push(value);
    let mut value = graph.clone();
    value.topology.player_ring[0] = PlayerId(999);
    invalid.push(value);
    let mut value = graph.clone();
    value.topology.participants.seats[0].seat = value.topology.participants.seats[1].seat;
    invalid.push(value);
    let mut value = graph.clone();
    value.topology.participants.seats[0].player = PlayerId(999);
    invalid.push(value);
    let mut value = graph.clone();
    value.players.swap(0, 1);
    invalid.push(value);
    let mut value = graph.clone();
    value.viewer = PlayerId(999);
    invalid.push(value);
    for value in invalid {
        assert_eq!(
            value.validate_topology(),
            Err(SimulationError::InvalidObservation)
        );
        assert!(matches!(
            MagicEngine::from_semantic_graph(
                MatchId([227; 16]),
                [228; 32],
                engine.card_pack().clone(),
                &value,
                &truth(&engine, graph),
            ),
            Err(SimulationError::InvalidObservation)
        ));
    }
    for missing in graph.players.iter().map(|player| player.id) {
        let mut hypothesis = truth(&engine, graph);
        hypothesis.libraries.remove(&missing);
        assert!(matches!(
            MagicEngine::from_semantic_graph(
                MatchId([227; 16]),
                [228; 32],
                engine.card_pack().clone(),
                graph,
                &hypothesis,
            ),
            Err(SimulationError::InvalidObservation)
        ));
    }
    let team = game(4, false, true);
    assert_eq!(
        team.semantic_reference_graph(PlayerId(30)),
        Err(SimulationError::UnsupportedProfile)
    );
}

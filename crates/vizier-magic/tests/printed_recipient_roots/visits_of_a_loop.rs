//! The private questions inside one visit of a loop over players.
use crate::common::{finish_payment, issued, pass, wire_pack};
use crate::knight::{object_in, root_with_graph};
use vizier_core::{MatchId, ObjectId, PlayerId};
use vizier_magic_wire::state::{
    DecisionValue, PlayerTopology, RegionPlacement, SeatId, TopologyDescriptor, ZoneKind,
};
use vizier_magic_wire::{
    EditorTurnBoundary, EditorTurnHistory, EditorZone, MagicCommand, MagicEngine, MagicOutcome,
    PositionEdit, SimulationError,
};

const SOURCE: &str = include_str!("visits_of_a_loop.jsonl");
const DRUID: &str = "6c2e6447-c32b-4b92-a3e6-4d770e3dd250";
/// Wandering Archaic // Explore the Vastlands.
const VASTLANDS: &str = "6556c4c0-b10d-4208-821b-0c0a49abd188";
const MUTALITH: &str = "7e6ca948-a66d-46a9-9174-ac7b75d7b348";
const SUCCESSION: &str = "1b95970c-e7eb-41c4-a8d2-9889b64b3c63";
const WARP_WORLD: &str = "50a228a2-c8b6-4416-b0ab-417926a9b9b6";
const MOUNTAIN: &str = "a3fb7228-e76b-4e96-a40e-20b5fed75685";
const FOREST: &str = "b34bb2dc-c1af-4d77-b0b3-a0fb342a5fc6";
const ISLAND: &str = "b2c6aa39-2d2a-459c-a555-fb48ba993373";
const A: PlayerId = PlayerId(1);
const B: PlayerId = PlayerId(2);
const C: PlayerId = PlayerId(3);

/// Three players with four basic lands in each library. A holds the card and
/// controls the lands that it needs.
fn open(card: &str, lands: &[&str]) -> MagicEngine {
    open_beside(card, lands, &[])
}

/// The same game with a creature for each of these players.
fn open_beside(card: &str, lands: &[&str], creatures: &[PlayerId]) -> MagicEngine {
    open_with(card, lands, creatures, ISLAND)
}

/// The same game with four of these cards in each library.
fn open_with(card: &str, lands: &[&str], creatures: &[PlayerId], library: &str) -> MagicEngine {
    let pack = wire_pack(SOURCE);
    let mut topology = TopologyDescriptor::standard_two_player([A, B], 20_i64.into());
    topology.players.push(PlayerTopology {
        seat: SeatId(2),
        player: C,
        starting_life: 20_i64.into(),
    });
    let decks = topology
        .players
        .iter()
        .map(|p| (p.player, vec![pack.id_for_oracle(library).unwrap(); 4]))
        .collect();
    let game =
        MagicEngine::new_with_topology(MatchId([93; 16]), [93; 32], pack, &topology, decks, 0)
            .unwrap();
    let mut draft = game.begin_position_edit().unwrap();
    let add = |oracle: &str, owner, destination| PositionEdit::Add {
        definition: game.card_pack().id_for_oracle(oracle).unwrap(),
        owner,
        destination,
        placement: RegionPlacement::Top,
    };
    let mut edits: Vec<_> = lands
        .iter()
        .map(|land| add(land, A, EditorZone::Battlefield))
        .collect();
    edits.extend(
        creatures
            .iter()
            .map(|player| add(MUTALITH, *player, EditorZone::Battlefield)),
    );
    edits.push(add(card, A, EditorZone::Hand(A)));
    edits.push(PositionEdit::Turn {
        player: A,
        boundary: EditorTurnBoundary::PrecombatMain,
        history: EditorTurnHistory::NewTurn,
    });
    draft.apply(0, &edits).unwrap();
    draft.fork(1, MatchId([94; 16])).unwrap()
}

/// Only `chooser` has a root at the question, and only that root shows library
/// cards: the `seen` cards of its own library that the question is about.
fn private_question(game: &MagicEngine, chooser: PlayerId, seen: usize) {
    for viewer in [A, B, C] {
        let decoded = root_with_graph(game, viewer, |graph| {
            assert!(graph.visible_other_hands.is_empty());
            assert_eq!(graph.decision_control.unwrap().authority, chooser);
            assert!(
                graph
                    .visible_library
                    .iter()
                    .all(|card| card.owner == viewer)
            );
            let inspected = graph
                .pending_object_group
                .as_ref()
                .map_or(0, |group| group.inspected.len());
            if viewer == chooser {
                assert_eq!(inspected, seen);
            } else {
                assert!(graph.visible_library.is_empty(), "{viewer:?}");
                assert!(graph.pending_object_group.is_none(), "{viewer:?}");
                assert!(graph.is_private_wait_for(viewer));
            }
        });
        if viewer == chooser {
            decoded.unwrap_or_else(|error| panic!("{viewer:?}: {error:?}"));
        } else {
            assert!(matches!(decoded, Err(SimulationError::IncompleteKnowledge)));
        }
    }
}

fn answers(game: &mut MagicEngine, id: &mut u64, player: PlayerId, value: DecisionValue) {
    *id = game.pending_command_id().unwrap().0;
    let question = game.pending_value_decision().unwrap();
    assert_eq!(question.player, player);
    let command = MagicCommand::ChooseValue {
        decision_id: question.id,
        decision_revision: question.expected_revision,
        value,
    };
    let outcome = issued(game, id, player, &command);
    assert!(!matches!(outcome, MagicOutcome::Rejected(_)), "{outcome:?}");
}

fn picks(game: &mut MagicEngine, id: &mut u64, player: PlayerId, cards: Vec<ObjectId>) {
    *id = game.pending_command_id().unwrap().0;
    let group = game.pending_object_group_decision().unwrap();
    assert_eq!(group.player, player);
    let command = group.choose(cards).unwrap();
    let outcome = issued(game, id, player, &command);
    assert!(!matches!(outcome, MagicOutcome::Rejected(_)), "{outcome:?}");
}

#[test]
fn each_question_of_a_visit_is_private_to_the_visited_player() {
    let mut game = open(DRUID, &[FOREST; 3]);
    let mut id = 1;
    let object = object_in(&game, Some(A), ZoneKind::Hand, DRUID);
    let cast = issued(&mut game, &mut id, A, &MagicCommand::CastSpell { object });
    finish_payment(&mut game, &mut id, cast);
    for _ in 0..6 {
        pass(&mut game, &mut id);
    }
    private_question(&game, B, 0);
    answers(&mut game, &mut id, B, DecisionValue::Bool(true));
    private_question(&game, B, 4);
    let library = game.pending_object_group_decision().unwrap().candidates;
    assert_eq!(library.len(), 4);
    let found = library[..2].to_vec();
    picks(&mut game, &mut id, B, found.clone());
    // The player chooses among the two found cards, which nobody else knows.
    private_question(&game, B, 2);
    let mut among = game.pending_object_group_decision().unwrap().candidates;
    among.sort_unstable();
    let mut expected = found.clone();
    expected.sort_unstable();
    assert_eq!(among, expected);
    picks(&mut game, &mut id, B, vec![found[0]]);
    // The visit of B is complete before C is asked.
    private_question(&game, C, 0);
    answers(&mut game, &mut id, C, DecisionValue::Bool(false));
    for viewer in [A, B, C] {
        root_with_graph(&game, viewer, |graph| {
            assert!(graph.visible_library.is_empty());
        })
        .unwrap_or_else(|error| panic!("{viewer:?}: {error:?}"));
    }
}

#[test]
fn a_look_of_a_visit_is_private_until_the_player_reveals() {
    let mut game = open(VASTLANDS, &[FOREST; 3]);
    let mut id = 1;
    let object = object_in(&game, Some(A), ZoneKind::Hand, VASTLANDS);
    let cast = issued(
        &mut game,
        &mut id,
        A,
        &MagicCommand::PlayBackFace { object },
    );
    finish_payment(&mut game, &mut id, cast);
    for _ in 0..3 {
        pass(&mut game, &mut id);
    }
    // Each player looks only as their own visit starts. The land and the
    // instant or sorcery card are two questions, and no sorcery is there.
    for player in [A, B, C] {
        let question = game.pending_object_group_decision().unwrap();
        assert_eq!(question.candidates.len(), 4);
        private_question(&game, player, 4);
        let taken = question.candidates[0];
        picks(&mut game, &mut id, player, vec![taken]);
    }
    for viewer in [A, B, C] {
        root_with_graph(&game, viewer, |_| {})
            .unwrap_or_else(|error| panic!("{viewer:?}: {error:?}"));
    }
}

/// The controller calls a coin for each opponent. Both calls come before
/// either result has an effect, and no call is open to the opponents.
#[test]
fn each_call_of_a_visit_belongs_to_the_controller() {
    let lands = [ISLAND, MOUNTAIN, FOREST, FOREST, FOREST, FOREST];
    let mut game = open(MUTALITH, &lands);
    let mut id = 1;
    let object = object_in(&game, Some(A), ZoneKind::Hand, MUTALITH);
    let cast = issued(&mut game, &mut id, A, &MagicCommand::CastSpell { object });
    finish_payment(&mut game, &mut id, cast);
    for _ in 0..6 {
        pass(&mut game, &mut id);
    }
    for _ in [B, C] {
        private_question(&game, A, 0);
        answers(&mut game, &mut id, A, DecisionValue::Bool(true));
    }
    for viewer in [A, B, C] {
        root_with_graph(&game, viewer, |_| {})
            .unwrap_or_else(|error| panic!("{viewer:?}: {error:?}"));
    }
}

/// The controller chooses the right side, so the last player in turn order
/// chooses second. Each player answers for themselves, and the choices are
/// open to all.
#[test]
fn visits_in_a_chosen_direction_ask_their_own_player() {
    let mut game = open_beside(SUCCESSION, &[ISLAND; 4], &[A, B, C]);
    let mut id = 1;
    let object = object_in(&game, Some(A), ZoneKind::Hand, SUCCESSION);
    let cast = issued(&mut game, &mut id, A, &MagicCommand::CastSpell { object });
    finish_payment(&mut game, &mut id, cast);
    for _ in 0..3 {
        pass(&mut game, &mut id);
    }
    private_question(&game, A, 0);
    answers(&mut game, &mut id, A, DecisionValue::VoteOption(1));
    for player in [A, C, B] {
        let question = game.pending_object_group_decision().unwrap();
        assert_eq!(question.player, player);
        let [creature] = question.candidates[..] else {
            panic!("one creature of the neighbour: {question:?}");
        };
        private_question(&game, player, 0);
        picks(&mut game, &mut id, player, vec![creature]);
    }
    for viewer in [A, B, C] {
        root_with_graph(&game, viewer, |_| {})
            .unwrap_or_else(|error| panic!("{viewer:?}: {error:?}"));
    }
}

/// Every player saw the revealed cards. The player who puts their own on the
/// bottom in any order does not show that order, so after the answer no other
/// player can name a card of that library (rule 401.4).
#[test]
fn the_order_of_revealed_cards_is_private_to_their_owner() {
    let creatures = [[B; 6], [C; 6]].concat();
    let mut game = open_with(WARP_WORLD, &[MOUNTAIN; 8], &creatures, SUCCESSION);
    let mut id = 1;
    let object = object_in(&game, Some(A), ZoneKind::Hand, WARP_WORLD);
    let cast = issued(&mut game, &mut id, A, &MagicCommand::CastSpell { object });
    finish_payment(&mut game, &mut id, cast);
    for _ in 0..3 {
        pass(&mut game, &mut id);
    }
    let mut ordered: Vec<PlayerId> = Vec::new();
    for chooser in [A, B, C] {
        let question = game.pending_object_group_decision().unwrap();
        assert_eq!(question.player, chooser);
        assert!(question.ordered && question.candidates.len() > 1);
        for viewer in [A, B, C] {
            let decoded = root_with_graph(&game, viewer, |graph| {
                assert_eq!(graph.decision_control.unwrap().authority, chooser);
                let seen = |owner| {
                    let cards = graph.visible_library.iter();
                    cards.filter(|card| card.owner == owner).count()
                };
                for player in &ordered {
                    assert_eq!(
                        seen(*player) > 0,
                        viewer == *player,
                        "{viewer:?} {player:?}"
                    );
                }
                // The question itself shows the cards to the asked player.
                let shown = graph
                    .pending_object_group
                    .as_ref()
                    .map_or_else(|| seen(chooser), |group| group.inspected.len());
                assert_eq!(shown, question.candidates.len(), "{viewer:?}");
                assert_eq!(graph.pending_object_group.is_some(), viewer == chooser);
                assert_eq!(graph.is_private_wait_for(viewer), viewer != chooser);
            });
            if viewer == chooser {
                decoded.unwrap_or_else(|error| panic!("{viewer:?}: {error:?}"));
            } else {
                assert!(matches!(decoded, Err(SimulationError::IncompleteKnowledge)));
            }
        }
        let mut cards = question.candidates.clone();
        cards.reverse();
        picks(&mut game, &mut id, chooser, cards);
        ordered.push(chooser);
    }
    // The triggers of the creatures that entered now ask their controllers.
    for viewer in [A, B, C] {
        let _next = root_with_graph(&game, viewer, |graph| {
            let mut cards = graph.visible_library.iter();
            assert!(cards.all(|card| card.owner == viewer), "{viewer:?}");
        });
    }
}

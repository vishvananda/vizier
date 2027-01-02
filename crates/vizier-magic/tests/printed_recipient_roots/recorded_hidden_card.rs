//! A wait keeps a card that a later instruction moves. An opponent who may not
//! look at that card learns nothing about it from the record (rule 406.3).
use crate::common::{finish_payment, issued, pass, region, view_roundtrip_and_root, wire_pack};
use crate::knight::{object_in, root_with_graph};
use vizier_core::{MatchId, ObjectId, PlayerId};
use vizier_magic_wire::state::ZoneKind::{self, Battlefield, Hand, Library};
use vizier_magic_wire::{
    MagicCommand, MagicEngine, PuzzleCard, PuzzleSetup, SemanticReferenceGraph, SimulationError,
};

const A: PlayerId = PlayerId(1);
const B: PlayerId = PlayerId(2);
const DISCOVER: &str = "1c2a3f13-6bcb-42ad-98f6-642151ad54f1";
const SHOCK: &str = "a9d288b8-cdc1-4e55-a0c9-d6edfc95e65d";
const VITALIZE: &str = "cd3226c6-bd47-4246-8ab3-01316c5d1809";
const BEAR: &str = "14c8f55d-d177-4c25-a931-ebeb9e6062a0";
const FOREST: &str = "b34bb2dc-c1af-4d77-b0b3-a0fb342a5fc6";
const GIANT: &str = "342199e0-15b6-4824-83da-25caef2592b3";
const ISLAND: &str = "b2c6aa39-2d2a-459c-a555-fb48ba993373";

fn setup(exiled: &str) -> MagicEngine {
    let pack = wire_pack(include_str!("recorded_hidden_card.jsonl"));
    let cards = [
        (DISCOVER, A, Hand),
        (ISLAND, A, Battlefield),
        (ISLAND, A, Battlefield),
        (ISLAND, A, Battlefield),
        (GIANT, A, Library),
        (FOREST, A, Library),
        (GIANT, A, Library),
        (BEAR, A, Library),
        (FOREST, A, Library),
        (exiled, A, Library),
        (BEAR, B, Battlefield),
        (FOREST, B, Library),
    ]
    .map(|(oracle, owner, zone): (_, _, ZoneKind)| PuzzleCard {
        definition: pack.id_for_oracle(oracle).unwrap(),
        owner,
        zone,
        tapped: false,
        plus_one_counters: 0,
        attached_to: None,
    })
    .to_vec();
    let setup = PuzzleSetup {
        life: [20, 20],
        cards,
    };
    MagicEngine::new_puzzle(MatchId([90; 16]), [90; 32], pack, &setup).unwrap()
}

/// `A` chooses this card of the library.
fn choose(game: &mut MagicEngine, card: ObjectId) {
    let pending = game.pending_object_group_decision().unwrap();
    assert_eq!(pending.authority, A);
    let command = pending.choose(vec![card]).unwrap();
    let mut id = game.pending_command_id().unwrap().0;
    issued(game, &mut id, A, &command);
}

/// `A` does not cast the card that the effect offers.
fn decline(game: &mut MagicEngine) {
    let pending = game.pending_object_choice_decision().unwrap();
    assert_eq!(pending.authority, A);
    let mut id = game.pending_command_id().unwrap().0;
    issued(game, &mut id, A, &pending.cancel());
}

/// `A` exiles this card face down and is offered to cast it.
fn offered(exiled: &str) -> MagicEngine {
    let mut game = setup(exiled);
    let mut id = 1;
    let object = object_in(&game, Some(A), Hand, DISCOVER);
    let outcome = issued(&mut game, &mut id, A, &MagicCommand::CastSpell { object });
    finish_payment(&mut game, &mut id, outcome);
    pass(&mut game, &mut id);
    pass(&mut game, &mut id);
    let card = object_in(&game, Some(A), Library, exiled);
    choose(&mut game, card);
    game
}

/// The graph that the root of this player starts from, and that root.
fn graph_and_root(
    game: &MagicEngine,
    viewer: PlayerId,
) -> (SemanticReferenceGraph, Result<MagicEngine, SimulationError>) {
    let mut seen = None;
    let root = root_with_graph(game, viewer, |graph| seen = Some(graph.clone()));
    (seen.unwrap(), root)
}

/// Rules 406.3 and 608.2c. The offer to cast waits between the exile and the
/// move into the hand, and that move reads the exiled card again. The record
/// of the wait names the card, and only `A` gets it. The graph of `B` is the
/// same for each card that `A` can have exiled, and the root of `B` refuses
/// the question that it does not show.
#[test]
fn a_recorded_face_down_card_stays_unknown_to_the_opponent() {
    let mut graphs = Vec::new();
    for exiled in [SHOCK, VITALIZE] {
        let game = offered(exiled);
        for viewer in [A, B] {
            view_roundtrip_and_root(&game, viewer, "Discover the Impossible", "offer");
        }
        let (own, root) = graph_and_root(&game, A);
        let progress = own.resolution_progress.as_ref().unwrap();
        assert!(!progress.values.is_empty(), "{progress:?}");
        let mut copy = root.unwrap();
        decline(&mut copy);
        object_in(&copy, Some(A), Hand, exiled);
        assert_eq!(region(&copy, A, Library).len(), 5);

        let (graph, root) = graph_and_root(&game, B);
        assert_eq!(graph.resolution_progress, None);
        assert_eq!(root.err(), Some(SimulationError::IncompleteKnowledge));
        graphs.push((own, graph));
    }
    let [(own, graph), (other, same)] = graphs.as_slice() else {
        panic!("two games");
    };
    assert_ne!(own, other);
    assert_eq!(graph, same);
}

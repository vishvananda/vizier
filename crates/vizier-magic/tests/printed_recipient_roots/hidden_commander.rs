//! The owner of a commander answers before an instruction puts it into a hand
//! or a library (rule 903.9b). A commander that comes from a hidden zone is
//! known to its owner alone (rule 400.2).
use crate::common::{finish_payment, issued, pass, view_roundtrip_and_root, wire_pack};
use crate::knight::{object_in, root_with_graph};
use vizier_core::{MatchId, PlayerId};
use vizier_magic_wire::state::ZoneKind::{self, Battlefield, Command, Hand, Library};
use vizier_magic_wire::state::{DesignationOccurrenceId, MagicState, Timestamp, commander};
use vizier_magic_wire::{
    MagicCommand, MagicEngine, PuzzleCard, PuzzleSetup, SemanticReferenceGraph, SimulationError,
};

const A: PlayerId = PlayerId(1);
const B: PlayerId = PlayerId(2);
const TWISTER: &str = "c823e687-6311-4c99-974b-fd77d204141a";
const ISLAND: &str = "b2c6aa39-2d2a-459c-a555-fb48ba993373";
const AKIRI: &str = "3e0a0276-b640-41c7-95bd-ba3067f5c911";
const TYMNA: &str = "d15642e4-e61c-4d29-af48-de837991245e";

/// `B` has two commanders, one in the hand and one in the library.
fn setup(held: &str, library: &str) -> MagicEngine {
    let pack = wire_pack(include_str!("hidden_commander.jsonl"));
    let mut rows = vec![(TWISTER, A, Hand), (held, B, Hand), (library, B, Library)];
    rows.extend([(ISLAND, A, Battlefield); 3]);
    rows.extend([(ISLAND, A, Library); 8]);
    rows.extend([(ISLAND, B, Library); 8]);
    let cards = rows
        .into_iter()
        .map(|(oracle, owner, zone): (_, _, ZoneKind)| PuzzleCard {
            definition: pack.id_for_oracle(oracle).unwrap(),
            owner,
            zone,
            tapped: false,
            plus_one_counters: 0,
            attached_to: None,
        })
        .collect();
    let setup = PuzzleSetup {
        life: [20, 20],
        cards,
    };
    let game = MagicEngine::new_puzzle(MatchId([91; 16]), [91; 32], pack, &setup).unwrap();
    designate(&game, &[(held, Hand), (library, Library)])
}

/// Make these cards the commanders of `B`, as the setup of a game does.
fn designate(game: &MagicEngine, commanders: &[(&str, ZoneKind)]) -> MagicEngine {
    let mut engine_record = game.serialization_record();
    let mut state_record = engine_record.state.serialization_record();
    for (oracle, zone) in commanders {
        let object = object_in(game, Some(B), *zone, oracle);
        let component = state_record
            .objects()
            .get(object)
            .unwrap()
            .representation
            .card_like()
            .unwrap()
            .components()[0];
        let occurrence = if *oracle == AKIRI { 1 } else { 2 };
        let designations = commander::plan_designation(
            state_record.components.get(component).unwrap(),
            B,
            DesignationOccurrenceId(occurrence),
            Timestamp(0),
        )
        .unwrap();
        state_record
            .components
            .get_mut(component)
            .unwrap()
            .designations = designations;
    }
    let state = MagicState::from_serialization_record(state_record);
    engine_record.state = state.clone();
    engine_record.initial_state = state;
    MagicEngine::from_serialization_record(game.card_pack().clone(), engine_record).unwrap()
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

/// `B` puts the commander of the question into the command zone.
fn accept(game: &mut MagicEngine, held: &str) {
    let card = object_in(game, Some(B), Hand, held);
    let pending = game.pending_object_group_decision().unwrap();
    assert_eq!(pending.authority, B);
    let command = pending.choose(vec![card]).unwrap();
    let mut id = game.pending_command_id().unwrap().0;
    issued(game, &mut id, B, &command);
    assert!(game.pending_object_group_decision().is_none());
    object_in(game, None, Command, held);
}

/// Rules 400.2 and 903.9b. `A` sees that `B` decides and nothing of the card:
/// the graph of `A` is the same for each commander that `B` can hold.
#[test]
fn a_question_about_a_held_commander_names_it_to_its_owner_alone() {
    let mut graphs = Vec::new();
    for (held, library) in [(AKIRI, TYMNA), (TYMNA, AKIRI)] {
        let mut game = setup(held, library);
        let mut id = 1;
        let object = object_in(&game, Some(A), Hand, TWISTER);
        let outcome = issued(&mut game, &mut id, A, &MagicCommand::CastSpell { object });
        finish_payment(&mut game, &mut id, outcome);
        pass(&mut game, &mut id);
        pass(&mut game, &mut id);
        for viewer in [A, B] {
            view_roundtrip_and_root(&game, viewer, "Timetwister", "held commander");
        }
        let (own, root) = graph_and_root(&game, B);
        assert_eq!(
            own.pending_object_group.as_ref().unwrap().candidates.len(),
            1
        );
        accept(&mut root.unwrap(), held);

        let (graph, root) = graph_and_root(&game, A);
        assert!(graph.pending_object_group.is_none());
        assert_eq!(root.err(), Some(SimulationError::IncompleteKnowledge));
        graphs.push((own, graph));
        accept(&mut game, held);
    }
    let [(own, graph), (other, same)] = graphs.as_slice() else {
        panic!("two games");
    };
    assert_ne!(own, other);
    assert_eq!(graph, same);
}

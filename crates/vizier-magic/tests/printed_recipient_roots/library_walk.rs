//! A source movement paid on resolution, followed by a filtered library walk.
use crate::common::{issued, issued_payment, region, wire_pack};
use crate::knight::{object_in, root, root_with_graph};
use vizier_core::{MatchId, ObjectId, PlayerId};
use vizier_magic_wire::state::{CardLikeRepresentation, ZoneKind};
use vizier_magic_wire::{
    AbilityActivation, MagicCommand, MagicEngine, MagicOutcome, PuzzleCard, PuzzleSetup,
    SimulationError,
};

const A: PlayerId = PlayerId(1);
const B: PlayerId = PlayerId(2);
const SPIRIT: &str = "fd26127d-6807-41e3-9dcf-20ef257d71d3";
const ISLAND: &str = "b2c6aa39-2d2a-459c-a555-fb48ba993373";
const FOREST: &str = "b34bb2dc-c1af-4d77-b0b3-a0fb342a5fc6";

fn fixture(islands: usize) -> MagicEngine {
    let pack = wire_pack(include_str!("library_walk.jsonl"));
    let card = |oracle, owner, zone| PuzzleCard {
        definition: pack.id_for_oracle(oracle).unwrap(),
        owner,
        zone,
        tapped: false,
        plus_one_counters: 0,
        attached_to: None,
    };
    let mut cards = vec![
        PuzzleCard {
            plus_one_counters: 1,
            ..card(SPIRIT, A, ZoneKind::Battlefield)
        },
        card(SPIRIT, A, ZoneKind::Library),
        card(FOREST, B, ZoneKind::Library),
    ];
    cards.extend((0..islands).map(|_| card(ISLAND, A, ZoneKind::Battlefield)));
    cards.extend((0..16).map(|_| card(FOREST, A, ZoneKind::Library)));
    MagicEngine::new_puzzle(
        MatchId([79; 16]),
        [79; 32],
        pack,
        &PuzzleSetup {
            life: [20, 20],
            cards,
        },
    )
    .unwrap()
}

fn spirit(game: &MagicEngine) -> ObjectId {
    object_in(game, None, ZoneKind::Battlefield, SPIRIT)
}

fn copies(game: &MagicEngine, zone: ZoneKind, oracle: &str) -> usize {
    let definition = game.card_pack().id_for_oracle(oracle).unwrap();
    let flow = game.state().active_flow_context().unwrap();
    let owner = (zone != ZoneKind::Battlefield).then_some(A);
    let objects = flow
        .objects_in(flow.location(zone, owner).unwrap())
        .unwrap();
    flow.objects()
        .filter(|(id, row)| {
            objects.contains(id)
                && row
                    .representation
                    .card_like()
                    .and_then(CardLikeRepresentation::card_definition)
                    == Some(definition)
        })
        .count()
}

fn pay(game: &mut MagicEngine) -> u64 {
    let pending = game.pending_payment().unwrap();
    assert_eq!(pending.player, A);
    let id = game.pending_command_id().unwrap();
    assert!(matches!(
        issued_payment(game, &pending, id),
        MagicOutcome::Committed(_)
    ));
    id.0 + 1
}

fn activate(game: &mut MagicEngine, mut id: u64) -> u64 {
    let command = MagicCommand::ActivateAbility {
        activation: AbilityActivation {
            source: spirit(game),
            ability_ordinal: 1,
        },
    };
    assert!(matches!(
        issued(game, &mut id, A, &command),
        MagicOutcome::SuspendedPayment(_)
    ));
    let mut payer = root(game, A).unwrap();
    pay(&mut payer);
    let observer = root_with_graph(game, B, |graph| {
        assert!(graph.pending);
        assert!(graph.pending_payment.is_none());
        assert!(graph.visible_library.is_empty());
    });
    match observer {
        Ok(other) => assert!(other.pending_payment().is_none()),
        Err(SimulationError::IncompleteKnowledge) => {}
        Err(error) => panic!("observer payment view: {error:?}"),
    }
    pay(game)
}

fn pass_pair(game: &mut MagicEngine, mut id: u64) -> u64 {
    for player in [A, B] {
        assert!(matches!(
            issued(game, &mut id, player, &MagicCommand::PassPriority),
            MagicOutcome::Committed(_)
        ));
    }
    id
}

fn resolve(game: &mut MagicEngine, id: u64) {
    let prior = spirit(game);
    pass_pair(game, id);
    assert_ne!(spirit(game), prior);
    check_result(game);
}

fn check_result(game: &MagicEngine) {
    assert_eq!(copies(game, ZoneKind::Battlefield, SPIRIT), 1);
    assert_eq!(copies(game, ZoneKind::Library, SPIRIT), 1);
    assert_eq!(copies(game, ZoneKind::Graveyard, SPIRIT), 0);
    assert_eq!(
        game.current_characteristics(spirit(game))
            .unwrap()
            .power
            .unwrap()
            .get(),
        5
    );
    let milled = region(game, A, ZoneKind::Graveyard).len();
    assert_eq!(copies(game, ZoneKind::Graveyard, FOREST), milled);
    assert_eq!(region(game, A, ZoneKind::Library).len() + milled, 17);
    assert_eq!(region(game, B, ZoneKind::Library).len(), 1);
}

#[test]
fn printed_filtered_walk_continues_from_both_recipients() {
    let mut game = fixture(2);
    for viewer in [A, B] {
        let mut independent = root(&game, viewer).unwrap();
        let id = activate(&mut independent, 1);
        resolve(&mut independent, id);
    }
    let id = activate(&mut game, 1);
    for viewer in [A, B] {
        let mut stacked = root_with_graph(&game, viewer, |graph| {
            assert_eq!(graph.stack.len(), 1);
            assert!(graph.stack[0].references.target_groups.is_empty());
            assert!(graph.visible_library.is_empty());
        })
        .unwrap();
        resolve(&mut stacked, 1);
    }
    resolve(&mut game, id);
    for viewer in [A, B] {
        let settled = root_with_graph(&game, viewer, |graph| {
            assert!(graph.stack.is_empty());
            assert!(graph.visible_library.is_empty());
        })
        .unwrap();
        check_result(&settled);
    }
}

#[test]
fn an_older_activation_cannot_move_the_returned_permanent() {
    let mut game = fixture(4);
    let first = activate(&mut game, 1);
    let second = activate(&mut game, first);
    let id = pass_pair(&mut game, second);
    check_result(&game);
    for viewer in [A, B] {
        let mut stacked = root_with_graph(&game, viewer, |graph| {
            assert_eq!(graph.stack.len(), 1);
            assert!(graph.stack[0].references.target_groups.is_empty());
            assert!(graph.visible_library.is_empty());
        })
        .unwrap();
        check_failed_cost(&mut stacked, 1);
    }
    check_failed_cost(&mut game, id);
}

fn check_failed_cost(game: &mut MagicEngine, id: u64) {
    let returned = spirit(game);
    let library = region(game, A, ZoneKind::Library);
    let graveyard = region(game, A, ZoneKind::Graveyard);
    pass_pair(game, id);
    assert_eq!(spirit(game), returned);
    assert_eq!(region(game, A, ZoneKind::Library), library);
    assert_eq!(region(game, A, ZoneKind::Graveyard), graveyard);
}

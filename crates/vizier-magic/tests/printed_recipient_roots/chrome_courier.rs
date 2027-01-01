//! The reveal is public. Only the controller may answer the library choice.
use super::common::{issued, issued_payment, pass, region, wire_pack};
use super::knight::{object_in, root, root_with_graph};
use vizier_core::{MatchId, PlayerId};
use vizier_magic_wire::state::{PhaseKind, ZoneKind};
use vizier_magic_wire::{
    MagicCommand, MagicEngine, MagicOutcome, ObjectGroupChoiceKind, PuzzleCard, PuzzleSetup,
    SimulationError, ViewerProjection,
};

const A: PlayerId = PlayerId(1);
const B: PlayerId = PlayerId(2);
const COURIER: &str = "a07ceaca-9964-4c24-937e-090b6643b327";
const MEMNITE: &str = "7663ac7c-1de3-4250-b96a-fae9dbd66a27";
const BEAR: &str = "14c8f55d-d177-4c25-a931-ebeb9e6062a0";
const PLAINS: &str = "bc71ebf6-2056-41f7-be35-b2e5c34afa99";
const ISLAND: &str = "b2c6aa39-2d2a-459c-a555-fb48ba993373";

fn fixture() -> (MagicEngine, u64) {
    let pack = wire_pack(include_str!("chrome-courier.jsonl"));
    let cards = [
        (COURIER, A, ZoneKind::Hand),
        (PLAINS, A, ZoneKind::Battlefield),
        (ISLAND, A, ZoneKind::Battlefield),
        (ISLAND, A, ZoneKind::Battlefield),
        (MEMNITE, A, ZoneKind::Library),
        (BEAR, A, ZoneKind::Library),
        (BEAR, B, ZoneKind::Library),
    ]
    .into_iter()
    .map(|(oracle, owner, zone)| PuzzleCard {
        definition: pack.id_for_oracle(oracle).unwrap(),
        owner,
        zone,
        tapped: false,
        plus_one_counters: 0,
        attached_to: None,
    })
    .collect();
    let mut game = MagicEngine::new_puzzle(
        MatchId([84; 16]),
        [84; 32],
        pack,
        &PuzzleSetup {
            life: [14, 19],
            cards,
        },
    )
    .unwrap();
    let mut id = 1;
    loop {
        let flow = game.state().active_flow_context().unwrap();
        let turn = &flow.flow().turn;
        if turn.phase == PhaseKind::PrecombatMain && turn.step.is_none() {
            break;
        }
        assert!(matches!(
            pass(&mut game, &mut id),
            MagicOutcome::Committed(_)
        ));
    }
    (game, id)
}

fn trigger(game: &mut MagicEngine, id: &mut u64) {
    for viewer in [A, B] {
        root(game, viewer).unwrap();
    }
    let object = object_in(game, Some(A), ZoneKind::Hand, COURIER);
    let cast = issued(game, id, A, &MagicCommand::CastSpell { object });
    if let MagicOutcome::SuspendedPayment(payment) = cast {
        let pending = game.pending_command_id().unwrap();
        assert!(matches!(
            issued_payment(game, &payment, pending),
            MagicOutcome::Committed(_)
        ));
        *id = pending.0 + 1;
    } else {
        assert!(matches!(cast, MagicOutcome::Committed(_)));
    }
    for viewer in [A, B] {
        root(game, viewer).unwrap();
    }
    for _ in 0..2 {
        assert!(matches!(pass(game, id), MagicOutcome::Committed(_)));
    }
    object_in(game, None, ZoneKind::Battlefield, COURIER);
}

fn wait(game: &mut MagicEngine, id: &mut u64) {
    assert!(matches!(pass(game, id), MagicOutcome::Committed(_)));
    assert!(matches!(
        pass(game, id),
        MagicOutcome::SuspendedObjectGroup(_)
    ));
}

fn answer(game: &mut MagicEngine, take: &str, other: &str, expected: i64) {
    let choice = game.pending_object_group_decision().unwrap();
    assert_eq!(choice.kind, ObjectGroupChoiceKind::LibrarySelection);
    assert_eq!((choice.player, choice.authority), (A, A));
    assert_eq!((choice.minimum, choice.maximum), (1, 1));
    assert!(!choice.ordered);
    let selected = object_in(game, Some(A), ZoneKind::Library, take);
    let rest = object_in(game, Some(A), ZoneKind::Library, other);
    assert_eq!(choice.candidates.len(), 2);
    assert!(choice.candidates.contains(&rest));
    assert!(choice.choose(Vec::new()).is_none());
    assert!(choice.choose(vec![selected, rest]).is_none());
    let command = choice.choose(vec![selected]).unwrap();
    assert!(
        game.player_view_action_for_command(
            &mut ViewerProjection::for_player_view(B, 7),
            B,
            &command,
        )
        .is_err()
    );
    let mut id = game.pending_command_id().unwrap().0;
    assert!(matches!(
        issued(game, &mut id, A, &command),
        MagicOutcome::Committed(_)
    ));
    assert!(game.pending_object_group_decision().is_none());
    for viewer in [A, B] {
        let copy = root_with_graph(game, viewer, |graph| {
            let life = |player| {
                graph
                    .players
                    .iter()
                    .find(|p| p.id == player)
                    .unwrap()
                    .life
                    .get()
            };
            assert_eq!((life(A), life(B)), (expected, 19));
        })
        .unwrap();
        assert!(region(&copy, A, ZoneKind::Library).is_empty());
        assert_eq!(region(&copy, A, ZoneKind::Hand).len(), 1);
        assert_eq!(region(&copy, A, ZoneKind::Graveyard).len(), 1);
        object_in(&copy, Some(A), ZoneKind::Hand, take);
        object_in(&copy, Some(A), ZoneKind::Graveyard, other);
    }
}

#[test]
fn revealed_selection_only_counts_the_artifact_sent_to_hand() {
    let (mut game, mut id) = fixture();
    trigger(&mut game, &mut id);
    for viewer in [A, B] {
        let mut independent = root(&game, viewer).unwrap();
        let mut next = id;
        wait(&mut independent, &mut next);
        answer(&mut independent, MEMNITE, BEAR, 17);
    }
    wait(&mut game, &mut id);
    let observer = root_with_graph(&game, B, |graph| {
        assert!(graph.is_private_wait_for(B));
        assert!(graph.pending_object_group.is_none());
        assert_eq!(graph.visible_library.len(), 2);
        for oracle in [MEMNITE, BEAR] {
            let definition = game.card_pack().id_for_oracle(oracle).unwrap();
            assert!(
                graph
                    .visible_library
                    .iter()
                    .any(|card| card.owner == A && card.definition == definition)
            );
        }
    });
    assert!(matches!(
        observer,
        Err(SimulationError::IncompleteKnowledge)
    ));
    let mut chooser = root_with_graph(&game, A, |graph| {
        let group = graph.pending_object_group.as_ref().unwrap();
        assert_eq!(group.decision_player, A);
        assert_eq!(group.candidates.len(), 2);
        assert_eq!(group.inspected.len(), 2);
    })
    .unwrap();
    answer(&mut chooser, BEAR, MEMNITE, 14);
    answer(&mut game, MEMNITE, BEAR, 17);
}

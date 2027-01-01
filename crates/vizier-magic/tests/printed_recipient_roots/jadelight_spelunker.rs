//! Explore one card at a time from the casting's X (rules 107.3m and 701.44).
use crate::common::{issued, issued_payment, pass, region, wire_pack};
use crate::knight::{cast_target, object_in, resolve, root, root_with_graph, tap_mana};
use vizier_core::{ActorId, CheckedI64, MatchId, PlayerId};
use vizier_magic_wire::state::{MagicEventKind, PerformedKeywordAction, PhaseKind, ZoneKind};
use vizier_magic_wire::{
    MagicCommand, MagicEngine, MagicOutcome, PuzzleCard, PuzzleSetup, SemanticRecordedValue,
    SimulationError, ViewerProjection, decode_checkpoint_bytes, encode_checkpoint_bytes,
};

const A: PlayerId = PlayerId(1);
const B: PlayerId = PlayerId(2);
const SOURCE: &str = "0a72d6cd-b4a7-4c42-90ba-a14f1733d00e";
const FOREST: &str = "b34bb2dc-c1af-4d77-b0b3-a0fb342a5fc6";
const BEAR: &str = "14c8f55d-d177-4c25-a931-ebeb9e6062a0";
const CRAB: &str = "075fd933-689c-4199-85bd-e7994d936145";
const SHOCK: &str = "a9d288b8-cdc1-4e55-a0c9-d6edfc95e65d";
const MOUNTAIN: &str = "a3fb7228-e76b-4e96-a40e-20b5fed75685";

fn fixture(top_first: &[&str]) -> (MagicEngine, u64) {
    let pack = wire_pack(include_str!("jadelight_spelunker.jsonl"));
    let rows = [
        (SOURCE, A, ZoneKind::Hand),
        (MOUNTAIN, B, ZoneKind::Battlefield),
        (SHOCK, B, ZoneKind::Hand),
        (BEAR, B, ZoneKind::Library),
    ];
    let cards = rows
        .into_iter()
        .chain(std::iter::repeat_n((FOREST, A, ZoneKind::Battlefield), 5))
        .chain(top_first.iter().rev().map(|id| (*id, A, ZoneKind::Library)))
        .map(|(id, owner, zone)| PuzzleCard {
            definition: pack.id_for_oracle(id).unwrap(),
            owner,
            zone,
            tapped: false,
            plus_one_counters: 0,
            attached_to: None,
        })
        .collect();
    let mut game = MagicEngine::new_puzzle(
        MatchId([111; 16]),
        [111; 32],
        pack,
        &PuzzleSetup {
            life: [20, 20],
            cards,
        },
    )
    .unwrap();
    let mut id = 1;
    loop {
        let context = game.state().active_flow_context().unwrap();
        let turn = &context.flow().turn;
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

fn power(game: &MagicEngine) -> i64 {
    let explorer = object_in(game, None, ZoneKind::Battlefield, SOURCE);
    game.current_characteristics(explorer)
        .unwrap()
        .power
        .unwrap()
        .get()
}

fn pay(game: &mut MagicEngine) {
    let payment = game.pending_payment().unwrap();
    let id = game.pending_command_id().unwrap();
    assert!(matches!(
        issued_payment(game, &payment, id),
        MagicOutcome::Committed(_)
    ));
}

fn announce(game: &mut MagicEngine, x: i64) {
    let choice = game.pending_variable_decision().unwrap();
    let command = choice.choose_x(CheckedI64::new(x)).unwrap();
    let mut id = game.pending_command_id().unwrap().0;
    assert!(matches!(
        issued(game, &mut id, A, &command),
        MagicOutcome::SuspendedPayment(_)
    ));
}

fn cast(game: &mut MagicEngine, id: &mut u64, x: i64) {
    let object = object_in(game, Some(A), ZoneKind::Hand, SOURCE);
    assert!(matches!(
        issued(game, id, A, &MagicCommand::CastSpell { object }),
        MagicOutcome::SuspendedVariables(_)
    ));
    // The other seat knows who must act, but cannot reconstruct the
    // private announcement or its payment before the cast commits.
    for variables in [true, false] {
        let mut copy = root(game, A).unwrap();
        assert!(matches!(
            root_with_graph(game, B, |graph| {
                assert_eq!(graph.decision_control.unwrap().authority, A);
                assert!(graph.pending_variables.is_none());
                assert!(graph.pending_payment.is_none());
            }),
            Err(SimulationError::IncompleteKnowledge)
        ));
        if variables {
            announce(&mut copy, x);
            announce(game, x);
        } else {
            pay(&mut copy);
            pay(game);
            *id += 1;
        }
    }
    for viewer in [A, B] {
        let mut copy = root(game, viewer).unwrap();
        resolve(&mut copy, &mut 100);
        assert_eq!(power(&copy), 1);
    }
    resolve(game, id);
    assert_eq!(power(game), 1);
}

fn reach_choice(game: &mut MagicEngine, id: &mut u64) {
    assert!(matches!(pass(game, id), MagicOutcome::Committed(_)));
    assert!(matches!(
        pass(game, id),
        MagicOutcome::SuspendedObjectGroup(_)
    ));
}

fn answer(game: &mut MagicEngine, top: &str, bury: bool) -> MagicOutcome {
    let choice = game.pending_object_group_decision().unwrap();
    let card = object_in(game, Some(A), ZoneKind::Library, top);
    assert_eq!(choice.candidates, [card]);
    assert_eq!((choice.player, choice.authority), (A, A));
    assert_eq!((choice.minimum, choice.maximum), (0, 1));
    assert!(!choice.ordered);
    assert!(choice.choose(vec![card, card]).is_none());
    let command = choice
        .choose(if bury { vec![card] } else { vec![] })
        .unwrap();
    // The next pass can present the same card to the same player. The
    // action from this wait cannot bind to that next one.
    let id = game.pending_command_id().unwrap();
    let mut projection = ViewerProjection::for_player_view(A, 7);
    let old = game.player_view_fence();
    let action = game
        .player_view_action_for_command(&mut projection, A, &command)
        .unwrap();
    let mut next = id.0;
    let result = issued(game, &mut next, A, &command);
    if game.pending_object_group_decision().is_some() {
        assert!(matches!(
            game.player_view_dispatch_at(&old, &mut projection, &action, ActorId(101), id),
            Err(SimulationError::InvalidAction)
        ));
    }
    result
}

fn wait_root(game: &MagicEngine, viewer: PlayerId, top: &str, done: i64) -> MagicEngine {
    let expected = game.card_pack().id_for_oracle(top).unwrap();
    root_with_graph(game, viewer, |graph| {
        let group = graph.pending_object_group.as_ref().unwrap();
        assert_eq!(graph.decision_control.unwrap().authority, A);
        assert_eq!(group.decision_player, A);
        assert!(group.prior.is_empty() && group.inspected.is_empty());
        let [shown] = graph.visible_library.as_slice() else {
            panic!("only the current reveal is visible");
        };
        assert_eq!(
            (shown.owner, shown.depth, shown.definition),
            (A, 0, expected)
        );
        assert_eq!(group.candidates, [shown.handle]);
        let progress = graph.resolution_progress.as_ref().unwrap();
        assert!(!progress.values.is_empty());
        let previous = if done == 0 {
            SemanticRecordedValue::Absent
        } else {
            SemanticRecordedValue::Integer(done)
        };
        assert_eq!(progress.values.last(), Some(&previous));
    })
    .unwrap()
}

fn checkpoint(game: &MagicEngine) -> MagicEngine {
    let bytes = encode_checkpoint_bytes(game);
    let copy = decode_checkpoint_bytes(&bytes, game.card_pack().clone()).unwrap();
    assert_eq!(game.state(), copy.state());
    assert_eq!(
        game.pending_object_group_decision(),
        copy.pending_object_group_decision()
    );
    copy
}

fn events(game: &MagicEngine) -> Vec<u64> {
    game.batches()
        .iter()
        .flat_map(|batch| &batch.events)
        .filter_map(|event| {
            if let MagicEventKind::KeywordActionPerformed {
                player: A,
                action: PerformedKeywordAction::Explore,
                amount,
                object: Some(_),
                ..
            } = &event.kind
            {
                Some(*amount)
            } else {
                None
            }
        })
        .collect()
}

#[test]
fn both_recipients_resume_each_public_explore_without_replaying_a_counter() {
    let (mut game, mut id) = fixture(&[FOREST, BEAR, CRAB, SHOCK]);
    let before = game.state().clone();
    let start = game.batches().len();
    for viewer in [A, B] {
        root_with_graph(&game, viewer, |graph| {
            assert!(graph.visible_library.is_empty());
            assert!(graph.visible_other_hands.is_empty());
        })
        .unwrap();
    }
    cast(&mut game, &mut id, 4);
    for viewer in [A, B] {
        let mut copy = root(&game, viewer).unwrap();
        reach_choice(&mut copy, &mut 100);
        assert_eq!(power(&copy), 2);
        object_in(&copy, Some(A), ZoneKind::Hand, FOREST);
    }
    reach_choice(&mut game, &mut id);
    // A public first land, then keep the bear, see it again and bury it.
    // The fourth pass reveals the crab. The fifth card stays unknown.
    for (done, top, bury) in [(1, BEAR, false), (2, BEAR, true), (3, CRAB, false)] {
        assert_eq!(power(&game), done + 1);
        let mut saved = checkpoint(&game);
        for viewer in [A, B] {
            let mut copy = wait_root(&game, viewer, top, done);
            assert_eq!(power(&copy), done + 1);
            object_in(&copy, Some(A), ZoneKind::Hand, FOREST);
            let outcome = answer(&mut copy, top, bury);
            if done < 3 {
                assert!(matches!(outcome, MagicOutcome::SuspendedObjectGroup(_)));
                assert_eq!(power(&copy), done + 2);
                let next = if bury { CRAB } else { BEAR };
                wait_root(&copy, viewer, next, done + 1);
            } else {
                assert!(matches!(outcome, MagicOutcome::Committed(_)));
                assert_eq!(power(&copy), 4);
                assert_eq!(region(&copy, A, ZoneKind::Library).len(), 2);
            }
        }
        if done == 1 {
            assert!(
                root_with_graph(&game, B, |graph| {
                    let progress = graph.resolution_progress.as_mut().unwrap();
                    *progress.values.last_mut().unwrap() = SemanticRecordedValue::Integer(4);
                })
                .is_err()
            );
            assert!(
                root_with_graph(&game, A, |graph| {
                    graph.visible_library.clear();
                })
                .is_err()
            );
        }
        let replay = answer(&mut saved, top, bury);
        let outcome = answer(&mut game, top, bury);
        assert_eq!(replay, outcome);
        assert_eq!(game.state(), saved.state());
    }
    assert_eq!(events(&game), [1, 2, 2, 2]);
    assert!(game.pending_object_group_decision().is_none());
    for viewer in [A, B] {
        let copy = root_with_graph(&game, viewer, |graph| {
            assert!(!graph.pending);
            assert_eq!(graph.visible_library.len(), 1);
            assert_eq!(graph.visible_library[0].depth, 0);
            assert_eq!(
                graph.visible_library[0].definition,
                game.card_pack().id_for_oracle(CRAB).unwrap()
            );
        })
        .unwrap();
        assert_eq!(power(&copy), 4);
        object_in(&copy, Some(A), ZoneKind::Graveyard, BEAR);
        object_in(&copy, Some(A), ZoneKind::Hand, FOREST);
    }
    let replay = MagicEngine::production_replay_with_pack(
        before,
        &game.batches()[start..],
        game.card_pack(),
    )
    .unwrap();
    assert_eq!(&replay, game.state());
}

#[test]
fn zero_skips_the_action_and_empty_library_still_explores_each_time() {
    for (x, library) in [(0, &[BEAR][..]), (3, &[][..])] {
        let (mut game, mut id) = fixture(library);
        cast(&mut game, &mut id, x);
        for viewer in [A, B] {
            let mut copy = root(&game, viewer).unwrap();
            resolve(&mut copy, &mut 100);
            assert_eq!(power(&copy), 1 + x);
            assert!(copy.pending_object_group_decision().is_none());
            assert_eq!(region(&copy, A, ZoneKind::Library).len(), library.len());
        }
        resolve(&mut game, &mut id);
        assert_eq!(events(&game), vec![0; usize::try_from(x).unwrap()]);
        assert_eq!(power(&game), 1 + x);
        for viewer in [A, B] {
            root_with_graph(&game, viewer, |graph| {
                assert!(graph.visible_library.is_empty());
            })
            .unwrap();
        }
    }
}

#[test]
fn removed_explorer_keeps_cast_x_and_controller_but_receives_no_counter() {
    let (mut game, mut id) = fixture(&[BEAR, FOREST, CRAB]);
    cast(&mut game, &mut id, 2);
    assert!(matches!(
        pass(&mut game, &mut id),
        MagicOutcome::Committed(_)
    ));
    tap_mana(&mut game, &mut id, B, MOUNTAIN, 1);
    let explorer = object_in(&game, None, ZoneKind::Battlefield, SOURCE);
    cast_target(&mut game, &mut id, B, SHOCK, explorer);
    resolve(&mut game, &mut id);
    object_in(&game, Some(A), ZoneKind::Graveyard, SOURCE);
    for viewer in [A, B] {
        let mut copy = root(&game, viewer).unwrap();
        reach_choice(&mut copy, &mut 100);
        let mut resumed = wait_root(&copy, viewer, BEAR, 0);
        assert!(matches!(
            answer(&mut resumed, BEAR, true),
            MagicOutcome::Committed(_)
        ));
        object_in(&resumed, Some(A), ZoneKind::Hand, FOREST);
        object_in(&resumed, Some(A), ZoneKind::Graveyard, BEAR);
        object_in(&resumed, Some(A), ZoneKind::Graveyard, SOURCE);
    }
    reach_choice(&mut game, &mut id);
    assert!(matches!(
        answer(&mut game, BEAR, true),
        MagicOutcome::Committed(_)
    ));
    assert_eq!(events(&game), [2, 1]);
    assert_eq!(region(&game, A, ZoneKind::Library).len(), 1);
}

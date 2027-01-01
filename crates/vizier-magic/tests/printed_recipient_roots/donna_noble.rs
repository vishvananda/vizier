//! Group simultaneous damage by recipient before lethal damage ends a pair.
use crate::bond_choice::{
    A, B, BOT, MOUNTAIN, SHOCK, answer, cast, committed, fixture, pair, resolve,
};
use crate::knight;
use vizier_magic_wire::state::{GameInt, ZoneKind};
use vizier_magic_wire::{
    MagicEngine, SemanticQueuedTrigger, SemanticTriggerCapture, SimulationError, Target,
};

const SOURCE: &str = include_str!("donna_noble.jsonl");
const DONNA: &str = "0d6e76aa-2966-48b7-be4e-2d3e2cc94fc1";
const BOLT: &str = "4457ed35-7c10-48c8-9776-456485fdf070";
const SWEEP: &str = "e4bcd4ea-e7cd-4471-8f3b-18bb51d3d70c";
const SLASH: &str = "8d98d674-6811-4d45-b22a-63792e272a2b";

fn choose_opponent(game: &mut MagicEngine, id: &mut u64) {
    let decision = game.pending_target_decision().unwrap();
    assert_eq!(decision.authority, A);
    assert_eq!(decision.groups.len(), 1);
    assert_eq!(decision.groups[0].legal_targets, [Target::Player(B)]);
    assert!(decision.choose_single(Target::Player(A)).is_none());
    let command = decision.choose_single(Target::Player(B)).unwrap();
    committed(&answer(game, id, &command));
}

fn life(game: &MagicEngine, expected: i64) {
    for viewer in [A, B] {
        knight::root_with_graph(game, viewer, |graph| {
            let total = |id| {
                graph
                    .players
                    .iter()
                    .find(|seat| seat.id == id)
                    .unwrap()
                    .life
                    .get()
            };
            assert_eq!(total(A), 20);
            assert_eq!(total(B), expected);
        })
        .unwrap();
    }
}

#[test]
fn damage_is_kept_after_the_recipient_leaves() {
    for (spell, victim, amount) in [(SLASH, DONNA, 4), (BOLT, BOT, 3), (SHOCK, DONNA, 2)] {
        let (mut game, mut id) = fixture(SOURCE, &[DONNA, MOUNTAIN], &[BOT, spell]);
        if victim == BOT {
            pair(&mut game, &mut id);
        }
        cast(&mut game, &mut id, spell, Some(victim));
        resolve(&mut game, &mut id);
        if spell != SHOCK {
            knight::object_in(&game, Some(A), ZoneKind::Graveyard, victim);
        }
        assert!(matches!(
            knight::root(&game, B),
            Err(SimulationError::IncompleteKnowledge)
        ));
        let mut chooser = knight::root(&game, A).unwrap();
        choose_opponent(&mut chooser, &mut id);
        for viewer in [A, B] {
            let mut copy = knight::root_with_graph(&chooser, viewer, |graph| {
                assert!(graph.relations.is_empty());
                let trigger = graph.stack[0].references.triggered.as_ref().unwrap();
                assert_eq!(
                    trigger.captures,
                    [SemanticTriggerCapture::Integer(GameInt::new(amount))]
                );
            })
            .unwrap();
            assert!(
                knight::root_with_graph(&chooser, viewer, |graph| {
                    let trigger = graph.stack[0].references.triggered.as_mut().unwrap();
                    trigger.captures[0] = SemanticTriggerCapture::Integer(GameInt::ZERO);
                })
                .is_err()
            );
            let mut serial = 100;
            resolve(&mut copy, &mut serial);
            life(&copy, 20 - amount);
        }
    }
}

#[test]
fn ordered_damage_survives_the_first_target_wait() {
    let (mut game, mut id) = fixture(SOURCE, &[DONNA, MOUNTAIN, MOUNTAIN], &[BOT, SWEEP]);
    pair(&mut game, &mut id);
    cast(&mut game, &mut id, SWEEP, None);
    resolve(&mut game, &mut id);
    let mut chooser = knight::root(&game, A).unwrap();
    assert!(matches!(
        knight::root(&game, B),
        Err(SimulationError::IncompleteKnowledge)
    ));
    let order = chooser.pending_trigger_order_decision().unwrap();
    assert_eq!(order.candidates.len(), 2);
    let command = order
        .choose(order.candidates.iter().rev().copied().collect())
        .unwrap();
    committed(&answer(&mut chooser, &mut id, &command));
    let mut first = knight::root_with_graph(&chooser, A, |graph| {
        let wait = graph.pending_targets.as_ref().unwrap();
        assert_eq!(wait.ordered_triggers.len(), 1);
    })
    .unwrap();
    assert!(matches!(
        knight::root_with_graph(&chooser, A, |graph| {
            let wait = graph.pending_targets.as_mut().unwrap();
            let SemanticQueuedTrigger::Card { announcement, .. } = &mut wait.ordered_triggers[0]
            else {
                panic!("expected a triggered ability");
            };
            announcement.captures.clear();
        }),
        Err(SimulationError::InvalidObservation)
    ));
    choose_opponent(&mut first, &mut id);
    let mut second = knight::root_with_graph(&first, A, |graph| {
        assert!(
            graph
                .pending_targets
                .as_ref()
                .unwrap()
                .ordered_triggers
                .is_empty()
        );
        assert_eq!(graph.stack.len(), 2);
    })
    .unwrap();
    choose_opponent(&mut second, &mut id);
    for viewer in [A, B] {
        let mut copy = knight::root(&second, viewer).unwrap();
        let mut serial = 100;
        resolve(&mut copy, &mut serial);
        life(&copy, 18);
        resolve(&mut copy, &mut serial);
        life(&copy, 16);
    }
}

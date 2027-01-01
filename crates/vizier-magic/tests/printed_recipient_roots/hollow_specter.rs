//! A combat hit names one player. The payer, the hand owner and the player
//! choosing among the revealed cards are bound separately at each pause.
use crate::common::{issued, pass, region, wire_pack};
use crate::knight::{object_in, root, root_with_graph};
use vizier_core::{MatchId, ObjectId, PlayerId};
use vizier_magic_wire::state::{PriorityState, StepKind, ZoneKind};
use vizier_magic_wire::{
    MagicCommand, MagicEngine, MagicOutcome, ManaPaymentChoice, PaymentSelection, PuzzleCard,
    PuzzleSetup, SimulationError,
};

const A: PlayerId = PlayerId(1);
const B: PlayerId = PlayerId(2);
const SPECTER: &str = "797aed94-c409-4441-88c1-baba7e212696";
const BEAR: &str = "14c8f55d-d177-4c25-a931-ebeb9e6062a0";
const ISLAND: &str = "b2c6aa39-2d2a-459c-a555-fb48ba993373";
const PLAINS: &str = "bc71ebf6-2056-41f7-be35-b2e5c34afa99";
const SWAMP: &str = "56719f6a-1a6c-4c0a-8d21-18f7d7350b68";

fn hand(game: &MagicEngine, card: &str) -> ObjectId {
    object_in(game, Some(B), ZoneKind::Hand, card)
}

fn deal_damage() -> MagicEngine {
    let pack = wire_pack(include_str!("hollow_specter.jsonl"));
    let mut rows = vec![
        (SPECTER, A, ZoneKind::Battlefield),
        (SWAMP, A, ZoneKind::Battlefield),
        (SWAMP, A, ZoneKind::Battlefield),
        (ISLAND, B, ZoneKind::Hand),
        (BEAR, B, ZoneKind::Hand),
        (PLAINS, B, ZoneKind::Hand),
    ];
    for player in [A, B] {
        rows.extend(std::iter::repeat_n((SWAMP, player, ZoneKind::Library), 4));
    }
    let cards = rows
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
        MatchId([90; 16]),
        [90; 32],
        pack,
        &PuzzleSetup {
            life: [20, 20],
            cards,
        },
    )
    .unwrap();
    for viewer in [A, B] {
        root(&game, viewer).expect("initial independent root");
    }
    let attacker = object_in(&game, None, ZoneKind::Battlefield, SPECTER);
    let mut id = 1;
    for _ in 0..32 {
        let flow = game.state().active_flow_context().unwrap();
        let flow = flow.flow();
        let outcome = if let Some(order) = game.pending_trigger_order_decision() {
            assert_eq!(order.candidates.len(), 1);
            let command = order.choose(order.candidates.clone()).unwrap();
            id = game.pending_command_id().unwrap().0;
            issued(&mut game, &mut id, order.authority, &command)
        } else if matches!(flow.priority, PriorityState::Window { .. }) {
            pass(&mut game, &mut id)
        } else if flow.turn.step == Some(StepKind::DeclareAttackers) {
            issued(
                &mut game,
                &mut id,
                A,
                &MagicCommand::DeclareAttackers {
                    attackers: vec![attacker],
                    attacker_defenders: Vec::new(),
                    defender: B,
                    bands: Vec::new(),
                },
            )
        } else {
            assert_eq!(flow.turn.step, Some(StepKind::DeclareBlockers));
            issued(
                &mut game,
                &mut id,
                B,
                &MagicCommand::DeclareBlockers { blocks: Vec::new() },
            )
        };
        if matches!(outcome, MagicOutcome::SuspendedPayment(_)) {
            return game;
        }
        assert!(matches!(outcome, MagicOutcome::Committed(_)), "{outcome:?}");
    }
    panic!("combat never offered a payment")
}

/// The other player can see the public reveals, but cannot resume this
/// private choice. The active chooser resumes from a separate decoded root.
fn wait(game: &MagicEngine, chooser: PlayerId, shown: &[&str]) -> MagicEngine {
    let mut expected: Vec<_> = shown
        .iter()
        .map(|card| game.card_pack().id_for_oracle(card).unwrap())
        .collect();
    expected.sort_unstable();
    let mut active = None;
    for viewer in [A, B] {
        let rebuilt = root_with_graph(game, viewer, |graph| {
            assert!(graph.pending);
            assert_eq!(graph.decision_control.unwrap().authority, chooser);
            if viewer == A {
                let mut visible: Vec<_> = graph
                    .visible_other_hands
                    .iter()
                    .map(|row| {
                        assert_eq!(row.owner, B);
                        row.definition
                    })
                    .collect();
                visible.sort_unstable();
                assert_eq!(visible, expected);
            } else {
                assert_eq!(graph.recipient_hand.len(), 3);
            }
            if viewer != chooser {
                assert!(graph.is_private_wait_for(viewer));
                assert!(graph.pending_object_group.is_none());
                assert!(graph.pending_payment.is_none());
            }
        });
        if viewer == chooser {
            active = Some(rebuilt.expect("chooser independent root"));
        } else {
            assert!(matches!(rebuilt, Err(SimulationError::IncompleteKnowledge)));
        }
    }
    active.unwrap()
}

fn pay(game: &mut MagicEngine, amount: Option<usize>) -> MagicOutcome {
    let pending = game.pending_payment().unwrap();
    assert_eq!(pending.player, A);
    assert_eq!(pending.authority, A);
    assert_eq!(pending.sources.len(), 2);
    let choice = amount.map_or(ManaPaymentChoice::Cancel, |amount| {
        ManaPaymentChoice::Pay(PaymentSelection {
            sources: pending.sources[..amount].to_vec(),
            ..PaymentSelection::default()
        })
    });
    let command = MagicCommand::ChoosePayment {
        decision_id: pending.id,
        decision_revision: pending.expected_revision,
        choice,
    };
    let mut id = game.pending_command_id().unwrap().0;
    issued(game, &mut id, A, &command)
}

fn select(game: &mut MagicEngine, player: PlayerId, cards: &[&str]) -> MagicOutcome {
    let pending = game.pending_object_group_decision().unwrap();
    assert_eq!((pending.player, pending.authority), (player, player));
    assert_eq!(pending.minimum, pending.maximum);
    assert_eq!(usize::try_from(pending.minimum).unwrap(), cards.len());
    if player == B {
        assert_eq!(pending.candidates.len(), 3);
    } else {
        assert_eq!(pending.candidates.len(), 2);
        assert!(!pending.candidates.contains(&hand(game, PLAINS)));
        assert!(pending.choose(vec![hand(game, PLAINS)]).is_none());
    }
    let command = pending
        .choose(cards.iter().map(|card| hand(game, card)).collect())
        .unwrap();
    let mut id = game.pending_command_id().unwrap().0;
    issued(game, &mut id, player, &command)
}

fn discarded(game: &MagicEngine) {
    assert_eq!(region(game, B, ZoneKind::Hand).len(), 2);
    assert_eq!(region(game, B, ZoneKind::Graveyard).len(), 1);
    assert!(region(game, A, ZoneKind::Graveyard).is_empty());
    hand(game, BEAR);
    hand(game, PLAINS);
    object_in(game, Some(B), ZoneKind::Graveyard, ISLAND);
}

#[test]
fn combat_payment_reveal_and_discard_resume_with_their_own_chooser() {
    let mut game = deal_damage();
    let mut payer = wait(&game, A, &[]);
    for state in [&mut game, &mut payer] {
        let outcome = pay(state, Some(2));
        assert!(
            matches!(outcome, MagicOutcome::SuspendedObjectGroup(_)),
            "{outcome:?}"
        );
    }
    let mut owner = wait(&game, B, &[]);
    for state in [&mut game, &mut owner] {
        let outcome = select(state, B, &[BEAR, ISLAND]);
        assert!(
            matches!(outcome, MagicOutcome::SuspendedObjectGroup(_)),
            "{outcome:?}"
        );
    }
    let mut chooser = wait(&game, A, &[BEAR, ISLAND]);
    for state in [&mut game, &mut chooser] {
        let outcome = select(state, A, &[ISLAND]);
        assert!(matches!(outcome, MagicOutcome::Committed(_)), "{outcome:?}");
        discarded(state);
    }
    for viewer in [A, B] {
        discarded(&root(&game, viewer).expect("resolved independent root"));
    }
}

#[test]
fn paid_amount_is_independent_of_damage_and_declining_reveals_nothing() {
    let game = deal_damage();
    for amount in [None, Some(0)] {
        let mut payer = wait(&game, A, &[]);
        let result = pay(&mut payer, amount);
        assert!(matches!(result, MagicOutcome::Committed(_)), "{result:?}");
        assert!(payer.open_decision().is_none());
        assert_eq!(region(&payer, B, ZoneKind::Hand).len(), 3);
        assert!(region(&payer, B, ZoneKind::Graveyard).is_empty());
        for viewer in [A, B] {
            root_with_graph(&payer, viewer, |graph| {
                if viewer == A {
                    assert!(graph.visible_other_hands.is_empty());
                }
            })
            .expect("resolved without reveal");
        }
    }
    let mut payer = wait(&game, A, &[]);
    let result = pay(&mut payer, Some(1));
    assert!(
        matches!(result, MagicOutcome::SuspendedObjectGroup(_)),
        "{result:?}"
    );
    let mut owner = wait(&payer, B, &[]);
    let result = select(&mut owner, B, &[ISLAND]);
    assert!(
        matches!(result, MagicOutcome::SuspendedObjectGroup(_)),
        "{result:?}"
    );
    let mut chooser = wait(&owner, A, &[ISLAND]);
    let pending = chooser.pending_object_group_decision().unwrap();
    assert_eq!(pending.candidates, [hand(&chooser, ISLAND)]);
    let command = pending.choose(pending.candidates.clone()).unwrap();
    let mut id = chooser.pending_command_id().unwrap().0;
    let result = issued(&mut chooser, &mut id, A, &command);
    assert!(matches!(result, MagicOutcome::Committed(_)), "{result:?}");
    discarded(&chooser);
}

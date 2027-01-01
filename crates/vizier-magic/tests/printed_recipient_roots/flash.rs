//! A hand decision followed by a payment for the object the move made.
use crate::common::{issued, issued_payment, pass, wire_pack};
use crate::knight::{object_in, root, root_with_graph, tap_mana};
use vizier_core::{MatchId, ObjectId, PlayerId};
use vizier_magic_wire::state::{
    DecisionValue, MagicEventKind, ObjectRole, PhaseKind, ZoneKind, ZoneMoveReason,
};
use vizier_magic_wire::{
    MagicCommand, MagicEngine, MagicOutcome, ManaPaymentChoice, PuzzleCard, PuzzleSetup,
    SimulationError,
};

const A: PlayerId = PlayerId(1);
const B: PlayerId = PlayerId(2);
const FLASH: &str = "3e057471-e415-4105-9064-8236a0a5047d";
const BEAR: &str = "14c8f55d-d177-4c25-a931-ebeb9e6062a0";
const CRAB: &str = "075fd933-689c-4199-85bd-e7994d936145";
const ZERO: &str = "7663ac7c-1de3-4250-b96a-fae9dbd66a27";
const ISLAND: &str = "b2c6aa39-2d2a-459c-a555-fb48ba993373";
const FOREST: &str = "b34bb2dc-c1af-4d77-b0b3-a0fb342a5fc6";

fn fixture() -> MagicEngine {
    let pack = wire_pack(include_str!("flash.jsonl"));
    let mut rows = vec![
        (FLASH, A, ZoneKind::Hand),
        (CRAB, A, ZoneKind::Hand),
        (BEAR, A, ZoneKind::Hand),
        (ZERO, A, ZoneKind::Hand),
        (ISLAND, A, ZoneKind::Hand),
        (BEAR, B, ZoneKind::Hand),
        (ISLAND, A, ZoneKind::Battlefield),
        (ISLAND, A, ZoneKind::Battlefield),
        (FOREST, A, ZoneKind::Battlefield),
    ];
    for player in [A, B] {
        rows.extend(std::iter::repeat_n((FOREST, player, ZoneKind::Library), 4));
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
        MatchId([77; 16]),
        [77; 32],
        pack,
        &PuzzleSetup {
            life: [20, 20],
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
    game
}

fn hand(game: &MagicEngine, card: &str) -> ObjectId {
    object_in(game, Some(A), ZoneKind::Hand, card)
}

fn start(game: &mut MagicEngine) {
    let mut id = 100;
    tap_mana(game, &mut id, A, ISLAND, 2);
    let cast = MagicCommand::CastSpell {
        object: hand(game, FLASH),
    };
    let outcome = issued(game, &mut id, A, &cast);
    if let MagicOutcome::SuspendedPayment(payment) = outcome {
        let command = game.pending_command_id().unwrap();
        issued_payment(game, &payment, command);
        id = command.0 + 1;
    } else {
        assert!(matches!(outcome, MagicOutcome::Committed(_)));
    }
    assert!(matches!(pass(game, &mut id), MagicOutcome::Committed(_)));
    assert!(matches!(
        pass(game, &mut id),
        MagicOutcome::SuspendedValueChoice(_) | MagicOutcome::Committed(_)
    ));
    assert_eq!(game.pending_value_decision().unwrap().authority, A);
}

fn offer(game: &mut MagicEngine, accept: bool) {
    let pending = game.pending_value_decision().unwrap();
    let command = MagicCommand::ChooseValue {
        decision_id: pending.id,
        decision_revision: pending.expected_revision,
        value: DecisionValue::Bool(accept),
    };
    let mut id = game.pending_command_id().unwrap().0;
    let outcome = issued(game, &mut id, A, &command);
    if accept {
        assert!(matches!(outcome, MagicOutcome::SuspendedObjectGroup(_)));
    } else {
        assert!(matches!(outcome, MagicOutcome::Committed(_)));
        assert!(game.open_decision().is_none());
        hand(game, BEAR);
        hand(game, ZERO);
        hand(game, CRAB);
    }
}

// Follow the actual transitions, including an entry and death committed
// together when the payer cannot afford the mana.
fn successor(game: &MagicEngine, old: ObjectId, reason: ZoneMoveReason) -> ObjectId {
    let mut moves = game
        .batches()
        .iter()
        .flat_map(|batch| &batch.events)
        .filter_map(|event| {
            if let MagicEventKind::ZoneChanged(batch) = &event.kind {
                Some(&batch.transitions)
            } else {
                None
            }
        })
        .flatten()
        .filter(|change| change.old_object == old);
    let change = moves.next().expect("zone change");
    assert!(moves.next().is_none());
    assert_eq!(change.reason, reason);
    assert_eq!(change.successors.len(), 1);
    let successor = &change.successors[0].object;
    if reason == ZoneMoveReason::Ordinary {
        assert!(matches!(&successor.role, ObjectRole::Permanent(p) if p.base_controller == A));
    } else {
        assert!(matches!(successor.role, ObjectRole::ZoneCard));
    }
    let new = successor.id;
    assert_ne!(new, old);
    new
}

fn choose(game: &mut MagicEngine, card: &str) {
    let group = game.pending_object_group_decision().unwrap();
    assert_eq!(group.authority, A);
    assert_eq!((group.minimum, group.maximum), (1, 1));
    assert_eq!(group.candidates.len(), 3);
    for oracle in [BEAR, CRAB, ZERO] {
        assert!(group.candidates.contains(&hand(game, oracle)));
    }
    assert!(!group.candidates.contains(&hand(game, ISLAND)));
    let old = hand(game, card);
    let command = MagicCommand::ChooseObjectGroup {
        decision_id: group.id,
        decision_revision: group.expected_revision,
        objects: vec![old],
    };
    let mut id = game.pending_command_id().unwrap().0;
    let outcome = issued(game, &mut id, A, &command);
    let entered = successor(game, old, ZoneMoveReason::Ordinary);
    if card == CRAB {
        assert!(matches!(outcome, MagicOutcome::Committed(_)));
        assert_eq!(
            successor(game, entered, ZoneMoveReason::Sacrifice),
            object_in(game, Some(A), ZoneKind::Graveyard, CRAB)
        );
    } else {
        assert!(matches!(outcome, MagicOutcome::SuspendedPayment(_)));
        assert_eq!(object_in(game, None, ZoneKind::Battlefield, card), entered);
        assert_eq!(game.pending_payment().unwrap().authority, A);
    }
}

fn settle(game: &mut MagicEngine, card: &str, pay: bool) {
    let entered = object_in(game, None, ZoneKind::Battlefield, card);
    let payment = game.pending_payment().unwrap();
    let command = game.pending_command_id().unwrap();
    if pay {
        issued_payment(game, &payment, command);
        assert_eq!(object_in(game, None, ZoneKind::Battlefield, card), entered);
    } else {
        let decline = MagicCommand::ChoosePayment {
            decision_id: payment.id,
            decision_revision: payment.expected_revision,
            choice: ManaPaymentChoice::Cancel,
        };
        let mut id = command.0;
        assert!(matches!(
            issued(game, &mut id, A, &decline),
            MagicOutcome::Committed(_)
        ));
        assert_eq!(
            successor(game, entered, ZoneMoveReason::Sacrifice),
            object_in(game, Some(A), ZoneKind::Graveyard, card)
        );
    }
    let forest = object_in(game, None, ZoneKind::Battlefield, FOREST);
    let flow = game.state().active_flow_context().unwrap();
    assert!(flow.objects().any(|(id, object)| {
        id == forest
            && matches!(&object.role, ObjectRole::Permanent(p)
            if p.tapped == (pay && card == BEAR))
    }));
    assert!(game.open_decision().is_none());
}

fn finished(game: &MagicEngine, card: &str, zone: ZoneKind) {
    for viewer in [A, B] {
        let copy = root(game, viewer).unwrap();
        let owner = (zone != ZoneKind::Battlefield).then_some(A);
        object_in(&copy, owner, zone, card);
        object_in(&copy, Some(A), ZoneKind::Graveyard, FLASH);
        object_in(&copy, Some(B), ZoneKind::Hand, BEAR);
        hand(&copy, ISLAND);
        assert!(copy.open_decision().is_none());
    }
}

#[test]
fn both_initial_roots_follow_the_entering_card_through_resolution() {
    let game = fixture();
    for viewer in [A, B] {
        let mut copy = root(&game, viewer).unwrap();
        start(&mut copy);
        offer(&mut copy, true);
        choose(&mut copy, BEAR);
        settle(&mut copy, BEAR, viewer == A);
        let zone = if viewer == A {
            ZoneKind::Battlefield
        } else {
            ZoneKind::Graveyard
        };
        finished(&copy, BEAR, zone);
    }
}

// The other player may rebuild a public decision. A concealed decision
// must withhold the continuation, even with the audit's hand hypothesis.
fn waiting(game: &MagicEngine, private_hand: bool, resume: impl Fn(&mut MagicEngine)) {
    for viewer in [A, B] {
        let mut hidden = false;
        let result = root_with_graph(game, viewer, |graph| {
            assert!(graph.pending);
            assert_eq!(graph.decision_control.unwrap().authority, A);
            hidden = graph.is_private_wait_for(viewer);
            if private_hand && viewer == B {
                assert!(hidden);
                assert!(graph.pending_object_group.is_none());
            }
        });
        if hidden {
            assert_eq!(viewer, B);
            assert!(matches!(result, Err(SimulationError::IncompleteKnowledge)));
        } else {
            resume(&mut result.unwrap());
        }
    }
}

#[test]
fn private_hand_selection_and_reduced_payment_resume_from_wire() {
    let mut game = fixture();
    start(&mut game);
    waiting(&game, false, |copy| {
        offer(copy, false);
        finished(copy, BEAR, ZoneKind::Hand);
    });
    offer(&mut game, true);
    waiting(&game, true, |copy| {
        choose(copy, CRAB);
        finished(copy, CRAB, ZoneKind::Graveyard);
    });
    for card in [ZERO, BEAR] {
        let mut selected = game.clone();
        choose(&mut selected, card);
        waiting(&selected, false, |copy| {
            let mut declined = copy.clone();
            settle(&mut declined, card, false);
            finished(&declined, card, ZoneKind::Graveyard);
            settle(copy, card, true);
            finished(copy, card, ZoneKind::Battlefield);
        });
    }
}

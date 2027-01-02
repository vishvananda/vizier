//! The two answers of an optional tap or untap, beside a delayed draw.
use crate::common::{issued, issued_payment, pass, view_roundtrip_and_root, wire_pack};
use crate::knight::{object_in, root};
use vizier_core::{ClientCommandId, MatchId, PlayerId};
use vizier_magic_wire::state::DecisionValue;
use vizier_magic_wire::state::{PhaseKind, ZoneKind};
use vizier_magic_wire::{MagicCommand, MagicEngine, MagicOutcome, PuzzleCard, PuzzleSetup, Target};

const SOURCE: &str = include_str!("tap_state_beside_draw.jsonl");
const JOLT: &str = "13f69c70-dc93-4983-b649-d91b22633eb9";
const LAND: &str = ISLAND;

const A: PlayerId = PlayerId(1);
const B: PlayerId = PlayerId(2);
const ISLAND: &str = "b2c6aa39-2d2a-459c-a555-fb48ba993373";
const BEAR: &str = "14c8f55d-d177-4c25-a931-ebeb9e6062a0";

/// A holds the cards and the untapped Islands; B holds one creature.
fn open(hand: &[&str]) -> (MagicEngine, u64) {
    let pack = wire_pack(SOURCE);
    let mut cards = Vec::new();
    let mut add = |oracle: &str, owner, zone| {
        cards.push(PuzzleCard {
            definition: pack.id_for_oracle(oracle).unwrap(),
            owner,
            zone,
            tapped: false,
            plus_one_counters: 0,
            attached_to: None,
        });
    };
    for _ in 0..6 {
        add(LAND, A, ZoneKind::Battlefield);
    }
    for _ in 0..3 {
        add(ISLAND, A, ZoneKind::Battlefield);
    }
    for &card in hand {
        add(card, A, ZoneKind::Hand);
    }
    add(BEAR, B, ZoneKind::Battlefield);
    for player in [A, B] {
        for _ in 0..4 {
            add(ISLAND, player, ZoneKind::Library);
        }
    }
    let mut game = MagicEngine::new_puzzle(
        MatchId([91; 16]),
        [91; 32],
        pack,
        &PuzzleSetup {
            life: [20, 20],
            cards,
        },
    )
    .unwrap();
    let mut id = 1;
    loop {
        let turn = &game.state().active_flow_context().unwrap().flow().turn;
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

/// Cast the card of A with one target and pay for it.
fn cast(game: &mut MagicEngine, id: &mut u64, oracle: &str, target: Target) {
    let object = object_in(game, Some(A), ZoneKind::Hand, oracle);
    let MagicOutcome::Suspended(choice) = issued(game, id, A, &MagicCommand::CastSpell { object })
    else {
        panic!("expected a spell target")
    };
    *id = game.pending_command_id().unwrap().0;
    let mut result = issued(game, id, A, &choice.choose_single(target).unwrap());
    if let MagicOutcome::SuspendedPayment(payment) = result {
        *id = game.pending_command_id().unwrap().0;
        result = issued_payment(game, &payment, ClientCommandId(*id));
        *id += 1;
    }
    assert!(matches!(result, MagicOutcome::Committed(_)), "{result:?}");
}

#[test]
fn the_tap_question_beside_a_draw_waits_in_both_recipient_roots() {
    let (mut game, mut id) = open(&[JOLT]);
    let bear = object_in(&game, None, ZoneKind::Battlefield, BEAR);
    cast(&mut game, &mut id, JOLT, Target::Object(bear));
    for _ in 0..2 {
        pass(&mut game, &mut id);
    }
    assert_eq!(game.pending_value_decision().unwrap().player, A);
    for viewer in [A, B] {
        view_roundtrip_and_root(&game, viewer, "tap", "public choice");
    }
    let mut copy = root(&game, A).unwrap();
    let mut local = copy.pending_command_id().unwrap().0;
    id = game.pending_command_id().unwrap().0;
    for (engine, command_id) in [(&mut copy, &mut local), (&mut game, &mut id)] {
        let pending = engine.pending_value_decision().unwrap();
        let answer = MagicCommand::ChooseValue {
            decision_id: pending.id,
            decision_revision: pending.expected_revision,
            value: DecisionValue::Bool(true),
        };
        let next = issued(engine, command_id, A, &answer);
        assert!(matches!(next, MagicOutcome::Committed(_)), "{next:?}");
        assert!(engine.pending_value_decision().is_none());
    }
}

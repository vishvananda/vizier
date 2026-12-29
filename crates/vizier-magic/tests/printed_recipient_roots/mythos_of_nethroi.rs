//! Printed conditional destruction across recipient views and independent roots.
use crate::common::{issued, issued_payment, pass, region, view_roundtrip_and_root, wire_pack};
use crate::knight::{object_in, resolve, root, tap_mana};
use vizier_core::{MatchId, PlayerId};
use vizier_magic_wire::state::{ManaKind, ObjectRole, PhaseKind, ZoneKind};
use vizier_magic_wire::{MagicCommand, MagicEngine, MagicOutcome, PuzzleCard, PuzzleSetup, Target};

const A: PlayerId = PlayerId(1);
const B: PlayerId = PlayerId(2);
const MYTHOS: &str = "16da72a3-d980-4dd8-99f2-8191cce00978";
const BEAR: &str = "14c8f55d-d177-4c25-a931-ebeb9e6062a0";
const ARTIFACT: &str = "17dbbca3-ac1c-4d4e-9618-3e66ac3ccd24";
const SWAMP: &str = "56719f6a-1a6c-4c0a-8d21-18f7d7350b68";
const FOREST: &str = "b34bb2dc-c1af-4d77-b0b3-a0fb342a5fc6";
const PLAINS: &str = "bc71ebf6-2056-41f7-be35-b2e5c34afa99";

fn both(game: &MagicEngine, stage: &str) {
    for viewer in [A, B] {
        view_roundtrip_and_root(game, viewer, "mythos-of-nethroi", stage);
        let graph = game.semantic_reference_graph(viewer).unwrap();
        assert!(
            graph.visible_other_hands.is_empty(),
            "opposing hand at {stage}"
        );
    }
}

fn fixture(green: bool, white: bool) -> (MagicEngine, u64) {
    let pack = wire_pack(include_str!("mythos_of_nethroi-sources.jsonl"));
    let mut rows = vec![
        (MYTHOS, A, ZoneKind::Hand),
        (BEAR, B, ZoneKind::Hand),
        (BEAR, B, ZoneKind::Battlefield),
        (ARTIFACT, B, ZoneKind::Battlefield),
    ];
    rows.extend(std::iter::repeat_n(
        (SWAMP, A, ZoneKind::Battlefield),
        3 - usize::from(green) - usize::from(white),
    ));
    if green {
        rows.push((FOREST, A, ZoneKind::Battlefield));
    }
    if white {
        rows.push((PLAINS, A, ZoneKind::Battlefield));
    }
    for player in [A, B] {
        rows.extend(std::iter::repeat_n((BEAR, player, ZoneKind::Library), 4));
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
        MatchId([227; 16]),
        [227; 32],
        pack,
        &PuzzleSetup {
            life: [20, 20],
            cards,
        },
    )
    .unwrap();
    let mut id = 1;
    for _ in 0..20 {
        let turn = &game.state().active_flow_context().unwrap().flow().turn;
        if turn.phase == PhaseKind::PrecombatMain && turn.step.is_none() {
            return (game, id);
        }
        assert!(matches!(
            pass(&mut game, &mut id),
            MagicOutcome::Committed(_)
        ));
    }
    panic!("precombat main");
}

fn spent(game: &MagicEngine) -> [i64; 3] {
    let object = object_in(game, None, ZoneKind::Stack, MYTHOS);
    let flow = game.state().active_flow_context().unwrap();
    let state = flow.objects().find(|(id, _)| *id == object).unwrap().1;
    let ObjectRole::Spell(spell) = &state.role else {
        panic!("spell on stack")
    };
    [ManaKind::Black, ManaKind::Green, ManaKind::White].map(|kind| {
        spell
            .payment
            .payments
            .iter()
            .filter(|payment| payment.kind == kind)
            .map(|payment| payment.amount.get())
            .sum()
    })
}

fn check_result(game: &MagicEngine, target: &str, destroyed: bool) {
    object_in(game, Some(A), ZoneKind::Graveyard, MYTHOS);
    let zone = if destroyed {
        ZoneKind::Graveyard
    } else {
        ZoneKind::Battlefield
    };
    object_in(game, if destroyed { Some(B) } else { None }, zone, target);
    assert_eq!(
        region(game, B, ZoneKind::Graveyard).len(),
        usize::from(destroyed)
    );
    let other = if target == BEAR { ARTIFACT } else { BEAR };
    object_in(game, None, ZoneKind::Battlefield, other);
    both(game, "resolved");
}

fn finish_announcement(game: &mut MagicEngine, target: &str) -> u64 {
    let mut id = game.pending_command_id().unwrap().0;
    let choice = game.pending_target_decision().expect("target decision");
    assert_eq!(choice.authority, A);
    let land = object_in(game, None, ZoneKind::Battlefield, SWAMP);
    let creature = object_in(game, None, ZoneKind::Battlefield, BEAR);
    let artifact = object_in(game, None, ZoneKind::Battlefield, ARTIFACT);
    assert!(choice.choose_single(Target::Object(land)).is_none());
    assert!(choice.choose_single(Target::Object(creature)).is_some());
    assert!(choice.choose_single(Target::Object(artifact)).is_some());
    let selected = if target == BEAR { creature } else { artifact };
    let command = choice.choose_single(Target::Object(selected)).unwrap();
    let outcome = issued(game, &mut id, A, &command);
    let MagicOutcome::SuspendedPayment(payment) = outcome else {
        panic!("payment: {outcome:?}")
    };
    both(game, "payment decision");
    let command_id = game.pending_command_id().unwrap();
    assert!(matches!(
        issued_payment(game, &payment, command_id),
        MagicOutcome::Committed(_)
    ));
    command_id.0 + 1
}

fn run_case(green: bool, white: bool, target: &str, destroyed: bool) {
    let (mut game, mut id) = fixture(green, white);
    both(&game, "initial");
    for (viewer, held) in [(A, MYTHOS), (B, BEAR)] {
        let graph = game.semantic_reference_graph(viewer).unwrap();
        let definition = game.card_pack().id_for_oracle(held).unwrap();
        assert!(
            graph
                .recipient_hand
                .iter()
                .any(|card| card.definition == definition)
        );
    }
    for viewer in [A, B] {
        root(&game, viewer).expect("initial independent root");
    }
    tap_mana(
        &mut game,
        &mut id,
        A,
        SWAMP,
        3 - usize::from(green) - usize::from(white),
    );
    if green {
        tap_mana(&mut game, &mut id, A, FOREST, 1);
    }
    if white {
        tap_mana(&mut game, &mut id, A, PLAINS, 1);
    }
    let card = object_in(&game, Some(A), ZoneKind::Hand, MYTHOS);
    let outcome = issued(
        &mut game,
        &mut id,
        A,
        &MagicCommand::CastSpell { object: card },
    );
    assert!(
        matches!(outcome, MagicOutcome::Suspended(_)),
        "target announcement: {outcome:?}"
    );
    both(&game, "target decision");
    let mut chooser = root(&game, A).expect("chooser root with target continuation");
    let mut chooser_id = finish_announcement(&mut chooser, target);
    let expected = [
        3 - i64::from(green) - i64::from(white),
        i64::from(green),
        i64::from(white),
    ];
    assert_eq!(spent(&chooser), expected);
    resolve(&mut chooser, &mut chooser_id);
    check_result(&chooser, target, destroyed);
    id = finish_announcement(&mut game, target);
    assert_eq!(spent(&game), expected);
    both(&game, "spell on stack");
    for viewer in [A, B] {
        let mut branch = root(&game, viewer).expect("independent stack root");
        assert_eq!(spent(&branch), expected);
        let mut branch_id = 9000 + u64::from(viewer.0) * 100;
        resolve(&mut branch, &mut branch_id);
        check_result(&branch, target, destroyed);
    }
    // The independently reconstructed branches must not consume the control spell.
    assert_eq!(spent(&game), expected);
    resolve(&mut game, &mut id);
    check_result(&game, target, destroyed);
}

#[test]
fn mythos_of_nethroi_printed_recipient_roots_conditional_destruction() {
    run_case(false, false, BEAR, true);
    run_case(false, false, ARTIFACT, false);
    run_case(true, false, ARTIFACT, false);
    run_case(false, true, ARTIFACT, false);
    run_case(true, true, ARTIFACT, true);
}

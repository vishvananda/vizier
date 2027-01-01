//! A timed counter restriction and a live targeting restriction (611.2c).
use crate::common::{issued, issued_payment, pass, wire_pack};
use crate::knight::{object_in, resolve, root, tap_mana};
use vizier_core::{MatchId, ObjectId, PlayerId};
use vizier_magic_wire::state::PhaseKind;
use vizier_magic_wire::state::ZoneKind::{Battlefield, Graveyard, Hand, Library, Stack};
use vizier_magic_wire::{MagicCommand, MagicEngine, MagicOutcome, PuzzleCard, PuzzleSetup, Target};

const A: PlayerId = PlayerId(1);
const B: PlayerId = PlayerId(2);
const VEIL: &str = "03f5946b-e000-4b39-a49f-1c31668b51bd";
const LEAK: &str = "c61fe162-2202-4e56-9ba0-393547f9875f";
const COUNTER: &str = "cc187110-1148-4090-bbb8-e205694a39f5";
const BLADE: &str = "59e7f2ae-4535-4191-98be-3e65b6b2befa";
const BOUNCE: &str = "837182db-1bf3-4a2c-bd01-1af9d9873561";
const BEAR: &str = "14c8f55d-d177-4c25-a931-ebeb9e6062a0";
const CRAB: &str = "075fd933-689c-4199-85bd-e7994d936145";
const FOREST: &str = "b34bb2dc-c1af-4d77-b0b3-a0fb342a5fc6";
const ISLAND: &str = "b2c6aa39-2d2a-459c-a555-fb48ba993373";
const SWAMP: &str = "56719f6a-1a6c-4c0a-8d21-18f7d7350b68";

fn setup(on_board: bool) -> (MagicEngine, u64) {
    let pack = wire_pack(include_str!("autumns_veil.jsonl"));
    let mut rows = vec![
        (VEIL, A, Hand),
        (BEAR, A, if on_board { Battlefield } else { Hand }),
        (CRAB, B, Battlefield),
        (COUNTER, B, Hand),
        (LEAK, B, Hand),
        (BOUNCE, B, Hand),
        (BLADE, B, Hand),
    ];
    rows.extend(std::iter::repeat_n((FOREST, A, Battlefield), 3));
    rows.extend(std::iter::repeat_n((ISLAND, B, Battlefield), 3));
    rows.extend(std::iter::repeat_n((SWAMP, B, Battlefield), 2));
    for player in [A, B] {
        rows.extend(std::iter::repeat_n((FOREST, player, Library), 4));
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
        MatchId([74; 16]),
        [74; 32],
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
        give_priority(&mut game, &mut id);
    }
    (game, id)
}

fn give_priority(game: &mut MagicEngine, id: &mut u64) {
    assert!(matches!(pass(game, id), MagicOutcome::Committed(_)));
}

fn cast(
    game: &mut MagicEngine,
    id: &mut u64,
    player: PlayerId,
    oracle: &str,
    target: Option<ObjectId>,
    excluded: Option<ObjectId>,
) {
    let object = object_in(game, Some(player), Hand, oracle);
    let mut result = issued(game, id, player, &MagicCommand::CastSpell { object });
    if let Some(target) = target {
        let MagicOutcome::Suspended(choice) = result else {
            panic!("expected a target decision");
        };
        let [group] = choice.groups.as_slice() else {
            panic!("expected one group");
        };
        assert!(group.legal_targets.contains(&Target::Object(target)));
        if let Some(excluded) = excluded {
            assert!(!group.legal_targets.contains(&Target::Object(excluded)));
        }
        *id = game.pending_command_id().unwrap().0;
        let command = choice.choose_single(Target::Object(target)).unwrap();
        result = issued(game, id, player, &command);
    }
    if let MagicOutcome::SuspendedPayment(payment) = result {
        let command = game.pending_command_id().unwrap();
        result = issued_payment(game, &payment, command);
        *id = command.0 + 1;
    }
    assert!(matches!(result, MagicOutcome::Committed(_)));
}

fn veil(game: &mut MagicEngine, id: &mut u64) {
    tap_mana(game, id, A, FOREST, 1);
    cast(game, id, A, VEIL, None, None);
    resolve(game, id);
    object_in(game, Some(A), Graveyard, VEIL);
}

fn challenged_spell(game: &mut MagicEngine, id: &mut u64) {
    tap_mana(game, id, A, FOREST, 2);
    cast(game, id, A, BEAR, None, None);
    give_priority(game, id);
    tap_mana(game, id, B, ISLAND, 2);
    let spell = object_in(game, None, Stack, BEAR);
    cast(game, id, B, COUNTER, Some(spell), None);
}

fn finish_counter(game: &mut MagicEngine, id: &mut u64) {
    resolve(game, id);
    object_in(game, Some(B), Graveyard, COUNTER);
    object_in(game, None, Stack, BEAR);
    resolve(game, id);
    object_in(game, None, Battlefield, BEAR);
}

fn bounce_only_the_crab(game: &mut MagicEngine, id: &mut u64) {
    give_priority(game, id);
    tap_mana(game, id, B, ISLAND, 1);
    let bear = object_in(game, None, Battlefield, BEAR);
    let crab = object_in(game, None, Battlefield, CRAB);
    cast(game, id, B, BOUNCE, Some(crab), Some(bear));
    resolve(game, id);
    object_in(game, Some(B), Hand, CRAB);
    object_in(game, None, Battlefield, BEAR);
}

#[test]
fn later_spells_and_later_creatures_are_protected_in_both_roots() {
    let (mut game, mut id) = setup(false);
    for viewer in [A, B] {
        root(&game, viewer).unwrap();
    }
    veil(&mut game, &mut id);
    for viewer in [A, B] {
        let mut copy = root(&game, viewer).unwrap();
        let mut next = 1000;
        challenged_spell(&mut copy, &mut next);
        finish_counter(&mut copy, &mut next);
        bounce_only_the_crab(&mut copy, &mut next);
    }
    challenged_spell(&mut game, &mut id);
    finish_counter(&mut game, &mut id);
    for viewer in [A, B] {
        let mut copy = root(&game, viewer).unwrap();
        let mut next = 1000;
        bounce_only_the_crab(&mut copy, &mut next);
    }
}

#[test]
fn blue_counter_on_stack_resolves_without_countering_in_both_roots() {
    let (mut game, mut id) = setup(false);
    challenged_spell(&mut game, &mut id);
    give_priority(&mut game, &mut id);
    veil(&mut game, &mut id);
    for viewer in [A, B] {
        let mut copy = root(&game, viewer).unwrap();
        let mut next = 1000;
        finish_counter(&mut copy, &mut next);
    }
}

#[test]
fn black_spell_loses_its_only_target_in_both_roots() {
    let (mut game, mut id) = setup(true);
    give_priority(&mut game, &mut id);
    tap_mana(&mut game, &mut id, B, SWAMP, 2);
    let bear = object_in(&game, None, Battlefield, BEAR);
    cast(&mut game, &mut id, B, BLADE, Some(bear), None);
    give_priority(&mut game, &mut id);
    veil(&mut game, &mut id);
    for viewer in [A, B] {
        let mut copy = root(&game, viewer).unwrap();
        let mut next = 1000;
        resolve(&mut copy, &mut next);
        object_in(&copy, Some(B), Graveyard, BLADE);
        object_in(&copy, None, Battlefield, BEAR);
        bounce_only_the_crab(&mut copy, &mut next);
    }
}

#[test]
fn declined_payment_preserves_the_countering_spell_identity() {
    let (mut game, mut id) = setup(false);
    veil(&mut game, &mut id);
    tap_mana(&mut game, &mut id, A, FOREST, 2);
    cast(&mut game, &mut id, A, BEAR, None, None);
    give_priority(&mut game, &mut id);
    tap_mana(&mut game, &mut id, B, ISLAND, 2);
    let spell = object_in(&game, None, Stack, BEAR);
    cast(&mut game, &mut id, B, LEAK, Some(spell), None);
    for viewer in [A, B] {
        let mut copy = root(&game, viewer).unwrap();
        let mut next = 1000;
        give_priority(&mut copy, &mut next);
        assert!(matches!(
            pass(&mut copy, &mut next),
            MagicOutcome::SuspendedPayment(_)
        ));
        crate::common::view_roundtrip_and_root(&copy, B, "autumns-veil", "decline");
        let mut resumed = root(&copy, A).unwrap();
        let payment = resumed.pending_payment().unwrap();
        assert_eq!((payment.player, payment.authority), (A, A));
        let decline = MagicCommand::ChoosePayment {
            decision_id: payment.id,
            decision_revision: payment.expected_revision,
            choice: vizier_magic_wire::ManaPaymentChoice::Cancel,
        };
        next = resumed.pending_command_id().unwrap().0;
        assert!(matches!(
            issued(&mut resumed, &mut next, A, &decline),
            MagicOutcome::Committed(_)
        ));
        object_in(&resumed, Some(B), Graveyard, LEAK);
        object_in(&resumed, None, Stack, BEAR);
        resolve(&mut resumed, &mut next);
        object_in(&resumed, None, Battlefield, BEAR);
    }
}

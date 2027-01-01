//! A graveyard observer uses the departing card's old characteristics (603.10a).
use crate::common::{issued, issued_payment, pass, region, view_roundtrip_and_root, wire_pack};
use crate::knight::{object_in, resolve, root};
use vizier_core::{MatchId, ObjectId, PlayerId};
use vizier_magic_wire::state::{PhaseKind, ZoneKind};
use vizier_magic_wire::{MagicCommand, MagicEngine, MagicOutcome, PuzzleCard, PuzzleSetup, Target};

const A: PlayerId = PlayerId(1);
const B: PlayerId = PlayerId(2);
const TITAN: &str = "1341b64e-1f8f-4613-abea-a337cd0169de";
const BEAR: &str = "14c8f55d-d177-4c25-a931-ebeb9e6062a0";
const SWAMP: &str = "56719f6a-1a6c-4c0a-8d21-18f7d7350b68";
const ISLAND: &str = "b2c6aa39-2d2a-459c-a555-fb48ba993373";
const PLAINS: &str = "bc71ebf6-2056-41f7-be35-b2e5c34afa99";
const RAISE: &str = "cbc9c731-181a-4f00-a7b0-eb7e56eac2ea";
const PURIFY: &str = "1dafc03b-6c45-4f28-8a1f-b4f1044adc97";
const REANIMATE: &str = "a044474a-cd72-4e9d-bd8d-a08f2de9cdc0";
const MURDER: &str = "938b4e2c-88d9-4637-bc00-e228920c9a78";
const FROG: &str = "74c4c1e2-c50d-4c8f-889a-0d5674dc6d67";

fn setup(rows: &[(&str, PlayerId, ZoneKind)]) -> MagicEngine {
    let pack = wire_pack(include_str!("ereboss_titan.jsonl"));
    let cards = rows
        .iter()
        .copied()
        .chain([(BEAR, A, ZoneKind::Library), (BEAR, B, ZoneKind::Library)])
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
        MatchId([72; 16]),
        [72; 32],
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
            return game;
        }
        assert!(matches!(
            pass(&mut game, &mut id),
            MagicOutcome::Committed(_)
        ));
    }
}

fn cast(game: &mut MagicEngine, id: &mut u64, spell: &str, target: ObjectId) {
    let object = object_in(game, Some(A), ZoneKind::Hand, spell);
    let MagicOutcome::Suspended(choice) = issued(game, id, A, &MagicCommand::CastSpell { object })
    else {
        panic!("target decision");
    };
    let command = choice.choose_single(Target::Object(target)).unwrap();
    *id = game.pending_command_id().unwrap().0;
    let MagicOutcome::SuspendedPayment(payment) = issued(game, id, A, &command) else {
        panic!("spell cost");
    };
    let pending = game.pending_command_id().unwrap();
    assert!(matches!(
        issued_payment(game, &payment, pending),
        MagicOutcome::Committed(_)
    ));
    *id = pending.0 + 1;
    resolve(game, id);
}

fn stack(game: &MagicEngine) -> usize {
    let flow = game.state().active_flow_context().unwrap();
    flow.objects_in(flow.location(ZoneKind::Stack, None).unwrap())
        .unwrap()
        .len()
}

fn discard(game: &mut MagicEngine) {
    let pending = game.pending_object_choice_decision().unwrap();
    assert_eq!(pending.authority, B);
    assert_eq!(pending.candidates.len(), 2);
    let card = object_in(game, Some(B), ZoneKind::Hand, ISLAND);
    let other = object_in(game, Some(A), ZoneKind::Hand, BEAR);
    assert!(!pending.candidates.contains(&other));
    let command = pending.choose(card).unwrap();
    let mut id = game.pending_command_id().unwrap().0;
    assert!(matches!(
        issued(game, &mut id, B, &command),
        MagicOutcome::Committed(_)
    ));
    for viewer in [A, B] {
        let copy = root(game, viewer).unwrap();
        assert_eq!(stack(&copy), 0);
        object_in(&copy, Some(B), ZoneKind::Hand, TITAN);
        object_in(&copy, Some(B), ZoneKind::Hand, SWAMP);
        object_in(&copy, Some(B), ZoneKind::Graveyard, ISLAND);
        assert_eq!(region(&copy, B, ZoneKind::Hand).len(), 2);
    }
}

#[test]
fn private_discard_and_decline_resume_from_both_recipient_histories() {
    use ZoneKind::{Battlefield, Graveyard, Hand};
    let initial = setup(&[
        (TITAN, B, Graveyard),
        (ISLAND, B, Hand),
        (SWAMP, B, Hand),
        (SWAMP, A, Battlefield),
        (RAISE, A, Hand),
        (BEAR, A, Graveyard),
    ]);
    for viewer in [A, B] {
        let mut game = root(&initial, viewer).unwrap();
        let mut id = 100;
        let bear = object_in(&game, Some(A), Graveyard, BEAR);
        cast(&mut game, &mut id, RAISE, bear);
        assert_eq!(stack(&game), 1);
        let mut waiting = root(&game, viewer).unwrap();
        object_in(&waiting, Some(A), Hand, BEAR);
        object_in(&waiting, Some(B), Graveyard, TITAN);
        assert!(matches!(
            pass(&mut waiting, &mut id),
            MagicOutcome::Committed(_)
        ));
        assert!(matches!(
            pass(&mut waiting, &mut id),
            MagicOutcome::SuspendedObjectChoice(_)
        ));
        view_roundtrip_and_root(&waiting, A, "graveyard departure", "private offer");
        let mut no = root(&waiting, B).unwrap();
        let decline = no.pending_object_choice_decision().unwrap().cancel();
        let mut pending = no.pending_command_id().unwrap().0;
        assert!(matches!(
            issued(&mut no, &mut pending, B, &decline),
            MagicOutcome::Committed(_)
        ));
        assert_eq!(stack(&no), 0);
        for seat in [A, B] {
            let copy = root(&no, seat).unwrap();
            object_in(&copy, Some(B), Graveyard, TITAN);
            assert_eq!(region(&copy, B, Hand).len(), 2);
        }
        let mut paying = root(&waiting, B).unwrap();
        object_in(&paying, Some(B), Graveyard, TITAN);
        discard(&mut paying);
    }
}

#[test]
fn only_opposing_creature_departures_while_waiting_in_the_graveyard_trigger() {
    use ZoneKind::{Battlefield, Graveyard, Hand};
    for (zone, owner, card, expected) in [
        (Graveyard, A, BEAR, 1),
        (Graveyard, B, BEAR, 0),
        (Graveyard, A, SWAMP, 0),
        (Battlefield, A, BEAR, 0),
        (Hand, A, BEAR, 0),
    ] {
        let initial = setup(&[
            (TITAN, B, zone),
            (ISLAND, B, Hand),
            (PLAINS, A, Battlefield),
            (PURIFY, A, Hand),
            (card, owner, Graveyard),
        ]);
        for viewer in [A, B] {
            let mut game = root(&initial, viewer).unwrap();
            let target = object_in(&game, Some(owner), Graveyard, card);
            let mut id = 100;
            cast(&mut game, &mut id, PURIFY, target);
            assert_eq!(stack(&game), expected);
            let copy = root(&game, viewer).unwrap();
            assert_eq!(stack(&copy), expected);
            object_in(&copy, None, ZoneKind::Exile, card);
        }
    }
}

#[test]
fn opponent_entry_and_ability_loss_change_destruction_in_both_roots() {
    use ZoneKind::{Battlefield, Graveyard, Hand};
    for setup_spell in [None, Some(REANIMATE), Some(FROG)] {
        let mut rows = vec![
            (TITAN, B, Battlefield),
            (MURDER, A, Hand),
            (SWAMP, A, Battlefield),
            (SWAMP, A, Battlefield),
            (SWAMP, A, Battlefield),
        ];
        if let Some(spell) = setup_spell {
            rows.push((spell, A, Hand));
            if spell == REANIMATE {
                rows.extend([(BEAR, B, Graveyard), (SWAMP, A, Battlefield)]);
            } else {
                rows.extend([(ISLAND, A, Battlefield), (ISLAND, A, Battlefield)]);
            }
        }
        let initial = setup(&rows);
        for viewer in [A, B] {
            let mut game = root(&initial, viewer).unwrap();
            let mut id = 200;
            if let Some(spell) = setup_spell {
                let target = if spell == REANIMATE {
                    object_in(&game, Some(B), Graveyard, BEAR)
                } else {
                    object_in(&game, None, Battlefield, TITAN)
                };
                cast(&mut game, &mut id, spell, target);
                assert_eq!(stack(&game), 0);
                game = root(&game, viewer).unwrap();
            }
            let titan = object_in(&game, None, Battlefield, TITAN);
            cast(&mut game, &mut id, MURDER, titan);
            let copy = root(&game, viewer).unwrap();
            if setup_spell.is_some() {
                object_in(&copy, Some(B), Graveyard, TITAN);
            } else {
                object_in(&copy, None, Battlefield, TITAN);
            }
        }
    }
}

#[test]
fn simultaneous_exile_keeps_the_offer_but_cannot_return_a_new_object() {
    use ZoneKind::{Battlefield, Exile, Graveyard, Hand};
    const PEACE: &str = "087f9ad7-e74f-40e2-8102-1ed2925d0418";
    let initial = setup(&[
        (TITAN, B, Graveyard),
        (BEAR, A, Graveyard),
        (SWAMP, B, Hand),
        (ISLAND, B, Hand),
        (PEACE, A, Hand),
        (PLAINS, A, Battlefield),
        (PLAINS, A, Battlefield),
    ]);
    for viewer in [A, B] {
        let mut game = root(&initial, viewer).unwrap();
        let mut id = 300;
        let object = object_in(&game, Some(A), Hand, PEACE);
        let MagicOutcome::SuspendedPayment(payment) =
            issued(&mut game, &mut id, A, &MagicCommand::CastSpell { object })
        else {
            panic!("enchantment cost");
        };
        let pending = game.pending_command_id().unwrap();
        assert!(matches!(
            issued_payment(&mut game, &payment, pending),
            MagicOutcome::Committed(_)
        ));
        id = pending.0 + 1;
        resolve(&mut game, &mut id);
        assert_eq!(stack(&game), 1);
        resolve(&mut game, &mut id);
        assert_eq!(stack(&game), 1);
        let mut copy = root(&game, viewer).unwrap();
        object_in(&copy, None, Exile, TITAN);
        object_in(&copy, None, Exile, BEAR);
        assert!(matches!(
            pass(&mut copy, &mut id),
            MagicOutcome::Committed(_)
        ));
        assert!(matches!(
            pass(&mut copy, &mut id),
            MagicOutcome::SuspendedObjectChoice(_)
        ));
        view_roundtrip_and_root(&copy, A, "simultaneous exile", "offer");
        let mut resumed = root(&copy, B).unwrap();
        let discard = object_in(&resumed, Some(B), Hand, ISLAND);
        let command = resumed
            .pending_object_choice_decision()
            .unwrap()
            .choose(discard)
            .unwrap();
        id = resumed.pending_command_id().unwrap().0;
        assert!(matches!(
            issued(&mut resumed, &mut id, B, &command),
            MagicOutcome::Committed(_)
        ));
        for seat in [A, B] {
            let after = root(&resumed, seat).unwrap();
            assert_eq!(stack(&after), 0);
            object_in(&after, None, Exile, TITAN);
            object_in(&after, None, Exile, ISLAND);
            assert_eq!(region(&after, B, Hand).len(), 1);
        }
    }
}

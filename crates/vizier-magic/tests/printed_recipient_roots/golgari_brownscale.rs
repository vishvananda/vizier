//! Graveyard departures use the card that existed before the move (603.10a).
use crate::common::{issued, issued_payment, pass, region, wire_pack};
use crate::knight::{object_in, resolve, root};
use vizier_core::{MatchId, PlayerId};
use vizier_magic_wire::state::{PhaseKind, ZoneKind};
use vizier_magic_wire::{
    MagicCommand, MagicEngine, MagicOutcome, PuzzleCard, PuzzleSetup, ReplacementChoiceKind, Target,
};

const A: PlayerId = PlayerId(1);
const B: PlayerId = PlayerId(2);
const CARD: &str = "34242c44-a987-412c-9652-5242b9b5200c";
const BEAR: &str = "14c8f55d-d177-4c25-a931-ebeb9e6062a0";
const ISLAND: &str = "b2c6aa39-2d2a-459c-a555-fb48ba993373";
const SWAMP: &str = "56719f6a-1a6c-4c0a-8d21-18f7d7350b68";
const DRAW: &str = "c81ca8ff-92f3-481e-82f7-0673b6c74ea0";
const RAISE: &str = "cbc9c731-181a-4f00-a7b0-eb7e56eac2ea";
const UNEARTH: &str = "4e0b647a-6e1a-421b-bca9-8d5e346bda80";
const PRIEST: &str = "8a76a9b9-3127-45fe-b20f-a8f643276281";

fn setup(spell: &str, library: usize, redirect: bool) -> MagicEngine {
    let pack = wire_pack(include_str!("golgari_brownscale.jsonl"));
    let mana = if spell == DRAW { ISLAND } else { SWAMP };
    let mut rows = vec![
        (CARD, A, ZoneKind::Graveyard),
        (mana, A, ZoneKind::Battlefield),
        (spell, A, ZoneKind::Hand),
        (BEAR, B, ZoneKind::Library),
    ];
    rows.extend(std::iter::repeat_n((BEAR, A, ZoneKind::Library), library));
    if redirect {
        rows.push((PRIEST, B, ZoneKind::Battlefield));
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
        MatchId([72; 16]),
        [72; 32],
        pack,
        &PuzzleSetup {
            life: [15, 19],
            cards,
        },
    )
    .unwrap();
    let mut id = 1;
    loop {
        let context = game.state().active_flow_context().unwrap();
        let turn = &context.flow().turn;
        if turn.phase == PhaseKind::PrecombatMain && turn.step.is_none() {
            return game;
        }
        assert!(matches!(
            pass(&mut game, &mut id),
            MagicOutcome::Committed(_)
        ));
    }
}

fn cast(game: &mut MagicEngine, id: &mut u64, spell: &str) {
    let object = object_in(game, Some(A), ZoneKind::Hand, spell);
    let mut outcome = issued(game, id, A, &MagicCommand::CastSpell { object });
    if spell != DRAW {
        let MagicOutcome::Suspended(targets) = outcome else {
            panic!("target a creature card");
        };
        let card = object_in(game, Some(A), ZoneKind::Graveyard, CARD);
        let choose = targets.choose_single(Target::Object(card)).unwrap();
        *id = game.pending_command_id().unwrap().0;
        outcome = issued(game, id, A, &choose);
    }
    let MagicOutcome::SuspendedPayment(payment) = outcome else {
        panic!("expected the printed spell cost");
    };
    let command = game.pending_command_id().unwrap();
    assert!(matches!(
        issued_payment(game, &payment, command),
        MagicOutcome::Committed(_)
    ));
    *id = command.0 + 1;
}

fn check(game: &MagicEngine, life: i64, stack: usize) {
    let flow = game.state().active_flow_context().unwrap();
    assert_eq!(flow.instance().players[&A].life.get(), life);
    assert_eq!(flow.instance().players[&B].life.get(), 19);
    let location = flow.location(ZoneKind::Stack, None).unwrap();
    assert_eq!(flow.objects_in(location).unwrap().len(), stack);
    assert!(game.open_decision().is_none());
}

fn resolve_life_trigger(game: &MagicEngine) {
    check(game, 15, 1);
    for viewer in [A, B] {
        let mut copy = root(game, viewer).unwrap();
        check(&copy, 15, 1);
        let card = object_in(&copy, Some(A), ZoneKind::Hand, CARD);
        assert_eq!(region(&copy, A, ZoneKind::Hand), [card]);
        let mut id = 2000;
        resolve(&mut copy, &mut id);
        check(&copy, 17, 0);
        for seat in [A, B] {
            check(&root(&copy, seat).unwrap(), 17, 0);
        }
    }
}

#[test]
fn graveyard_return_triggers_only_for_the_actual_hand_destination() {
    for (spell, redirect) in [(RAISE, false), (UNEARTH, false), (UNEARTH, true)] {
        let game = setup(spell, 2, redirect);
        for viewer in [A, B] {
            let mut copy = root(&game, viewer).unwrap();
            let mut id = 1000;
            cast(&mut copy, &mut id, spell);
            resolve(&mut copy, &mut id);
            if spell == RAISE {
                resolve_life_trigger(&copy);
            } else {
                let zone = if redirect {
                    ZoneKind::Exile
                } else {
                    ZoneKind::Battlefield
                };
                check(&copy, 15, 0);
                for seat in [A, B] {
                    let after = root(&copy, seat).unwrap();
                    check(&after, 15, 0);
                    object_in(&after, None, zone, CARD);
                }
            }
        }
    }
}

#[test]
fn both_recipients_resume_the_public_dredge_offer_and_resolve_the_return() {
    let mut game = setup(DRAW, 2, false);
    let mut id = 1000;
    cast(&mut game, &mut id, DRAW);
    assert!(matches!(
        pass(&mut game, &mut id),
        MagicOutcome::Committed(_)
    ));
    let outcome = pass(&mut game, &mut id);
    assert!(matches!(
        outcome,
        MagicOutcome::SuspendedReplacement(_) | MagicOutcome::Committed(_)
    ));
    assert!(game.pending_replacement_decision().is_some());
    for viewer in [A, B] {
        for accept in [true, false] {
            let mut copy = root(&game, viewer).unwrap();
            let pending = copy.pending_replacement_decision().unwrap();
            assert_eq!((pending.player, pending.authority), (A, A));
            let [offer] = pending.options.as_slice() else {
                panic!("one eligible dredge card");
            };
            let source = object_in(&copy, Some(A), ZoneKind::Graveyard, CARD);
            assert_eq!(offer.source, Some(source));
            assert_eq!(offer.kind, ReplacementChoiceKind::SkipDraw);
            assert_ne!(offer.id, 0);
            let command = pending.choose(if accept { offer.id } else { 0 }).unwrap();
            let mut next = copy.pending_command_id().unwrap().0;
            assert!(matches!(
                issued(&mut copy, &mut next, A, &command),
                MagicOutcome::Committed(_)
            ));
            if accept {
                assert!(region(&copy, A, ZoneKind::Library).is_empty());
                assert_eq!(region(&copy, A, ZoneKind::Graveyard).len(), 3);
                resolve_life_trigger(&copy);
            } else {
                check(&copy, 15, 0);
                assert_eq!(region(&copy, A, ZoneKind::Library).len(), 1);
                assert_eq!(object_in(&copy, Some(A), ZoneKind::Graveyard, CARD), source);
                object_in(&copy, Some(A), ZoneKind::Hand, BEAR);
                for seat in [A, B] {
                    check(&root(&copy, seat).unwrap(), 15, 0);
                }
            }
        }
    }
}

#[test]
fn a_short_library_forces_the_normal_draw_in_both_roots() {
    let game = setup(DRAW, 1, false);
    for viewer in [A, B] {
        let mut copy = root(&game, viewer).unwrap();
        let mut id = 1000;
        cast(&mut copy, &mut id, DRAW);
        resolve(&mut copy, &mut id);
        check(&copy, 15, 0);
        assert!(region(&copy, A, ZoneKind::Library).is_empty());
        object_in(&copy, Some(A), ZoneKind::Hand, BEAR);
        object_in(&copy, Some(A), ZoneKind::Graveyard, CARD);
    }
}

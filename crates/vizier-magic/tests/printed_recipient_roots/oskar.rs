//! A discard-triggered cast keeps the event's object through the offer,
//! the announcement of targets and payment (400.7e, 601.2, 608.2g).
use crate::common::{issued, issued_payment, issued_payment_with_picks, pass, region, wire_pack};
use crate::knight::{object_in, resolve, root, root_with_graph};
use vizier_core::{MatchId, PlayerId};
use vizier_magic_wire::state::{ObjectRole, PhaseKind, ZoneKind};
use vizier_magic_wire::{
    AbilityActivation, MagicCommand, MagicEngine, MagicOutcome, PaymentSubject, PuzzleCard,
    PuzzleSetup, SimulationError, Target,
};

const A: PlayerId = PlayerId(1);
const B: PlayerId = PlayerId(2);
const OSKAR: &str = "14c2c818-0ce2-4809-a5ff-ee4a6253defa";
const SNAKE: &str = "fb1d521f-cb64-4b87-b3f4-a74e91a60349";
const GROWTH: &str = "5748ebf1-24e3-499d-ab7c-c2cebd462a24";
const FOREST: &str = "b34bb2dc-c1af-4d77-b0b3-a0fb342a5fc6";
const MOUNTAIN: &str = "a3fb7228-e76b-4e96-a40e-20b5fed75685";
const ISLAND: &str = "b2c6aa39-2d2a-459c-a555-fb48ba993373";
const SWAMP: &str = "56719f6a-1a6c-4c0a-8d21-18f7d7350b68";
const BEAR: &str = "14c8f55d-d177-4c25-a931-ebeb9e6062a0";
const CRAB: &str = "075fd933-689c-4199-85bd-e7994d936145";
const BOLT: &str = "4457ed35-7c10-48c8-9776-456485fdf070";
const CRYPT: &str = "1573f7f9-672c-421a-b1ac-3d0d8aea59ca";

fn fixture(rows: &[(&str, PlayerId, ZoneKind)]) -> MagicEngine {
    let pack = wire_pack(include_str!("oskar.jsonl"));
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
        MatchId([80; 16]),
        [80; 32],
        pack,
        &PuzzleSetup {
            life: [20, 20],
            cards,
        },
    )
    .unwrap();
    let mut id = 1;
    while game
        .state()
        .active_flow_context()
        .unwrap()
        .flow()
        .turn
        .phase
        != PhaseKind::PrecombatMain
    {
        assert!(matches!(
            pass(&mut game, &mut id),
            MagicOutcome::Committed(_)
        ));
    }
    game
}

fn tapped(game: &MagicEngine, land: &str) -> bool {
    let object = object_in(game, None, ZoneKind::Battlefield, land);
    let context = game.state().active_flow_context().unwrap();
    context.objects().any(|(id, row)| {
        id == object && matches!(&row.role, ObjectRole::Permanent(permanent) if permanent.tapped)
    })
}

fn power(game: &MagicEngine) -> i64 {
    let snake = object_in(game, None, ZoneKind::Battlefield, SNAKE);
    game.current_characteristics(snake)
        .unwrap()
        .power
        .unwrap()
        .get()
}

// An opponent's observation must not supply the private candidate list.
// Reconstructing from public priority before the offer is mandatory for both.
fn chooser(game: &MagicEngine) -> MagicEngine {
    let waiting = root_with_graph(game, B, |graph| {
        assert!(graph.pending);
        assert!(graph.draw_cast_source.is_none());
    });
    assert!(matches!(waiting, Err(SimulationError::IncompleteKnowledge)));
    root(game, A).expect("chooser resumes the serialized offer")
}

fn discard(game: &mut MagicEngine, id: &mut u64) {
    let source = object_in(game, None, ZoneKind::Battlefield, SNAKE);
    let card = object_in(game, Some(A), ZoneKind::Hand, GROWTH);
    let activate = MagicCommand::ActivateAbility {
        activation: AbilityActivation {
            source,
            ability_ordinal: 1,
        },
    };
    let MagicOutcome::SuspendedPayment(payment) = issued(game, id, A, &activate) else {
        panic!("choose the card to discard")
    };
    let command_id = game.pending_command_id().unwrap();
    let outcome = issued_payment_with_picks(game, &payment, command_id, &[card]);
    assert!(matches!(outcome, MagicOutcome::Committed(_)));
    *id = command_id.0 + 1;
}

fn reach_offer(game: &mut MagicEngine, id: &mut u64) {
    assert!(matches!(pass(game, id), MagicOutcome::Committed(_)));
    assert!(matches!(
        pass(game, id),
        MagicOutcome::SuspendedObjectChoice(_)
    ));
    let offer = game.pending_object_choice_decision().unwrap();
    assert_eq!(offer.authority, A);
    assert_eq!(offer.candidates.len(), 1);
    let discarded = object_in(game, Some(A), ZoneKind::Graveyard, GROWTH);
    assert_eq!(offer.candidates, [discarded]);
    let prior = object_in(game, Some(A), ZoneKind::Graveyard, BOLT);
    assert!(offer.choose(prior).is_none());
}

fn answer(game: &mut MagicEngine, take: bool) -> MagicOutcome {
    let offer = game.pending_object_choice_decision().unwrap();
    let command = if take {
        let discarded = object_in(game, Some(A), ZoneKind::Graveyard, GROWTH);
        offer.choose(discarded).unwrap()
    } else {
        offer.cancel()
    };
    let mut id = game.pending_command_id().unwrap().0;
    issued(game, &mut id, A, &command)
}

#[test]
fn captured_discard_resumes_targets_and_normal_payment_from_both_roots() {
    let initial = fixture(&[
        (OSKAR, A, ZoneKind::Battlefield),
        (SNAKE, A, ZoneKind::Battlefield),
        (FOREST, A, ZoneKind::Battlefield),
        (GROWTH, A, ZoneKind::Hand),
        (BEAR, A, ZoneKind::Hand),
        (MOUNTAIN, A, ZoneKind::Battlefield),
        (BOLT, A, ZoneKind::Graveyard),
    ]);
    let mut live = root(&initial, A).unwrap();
    root(&initial, B).unwrap();
    discard(&mut live, &mut 100);
    for viewer in [A, B] {
        let mut game = root(&live, viewer).expect("public trigger and discard");
        reach_offer(&mut game, &mut 200);
        let forged = root_with_graph(&game, A, |graph| {
            let source = graph.draw_cast_source.as_mut().unwrap();
            let other = graph
                .zones
                .iter()
                .flat_map(|zone| &zone.cards)
                .find(|card| card.handle != source.drawn[0])
                .unwrap()
                .handle;
            source.drawn = vec![other];
            graph.pending_object_choice.as_mut().unwrap().candidates = vec![other];
        });
        assert!(matches!(forged, Err(SimulationError::InvalidObservation)));

        let mut offered = chooser(&game);
        let mut declined = offered.clone();
        assert!(matches!(
            answer(&mut declined, false),
            MagicOutcome::Committed(_)
        ));
        resolve(&mut declined, &mut 300);
        assert_eq!(power(&declined), 3);
        assert!(!tapped(&declined, FOREST));
        assert_eq!(region(&declined, A, ZoneKind::Graveyard).len(), 2);

        assert!(matches!(
            answer(&mut offered, true),
            MagicOutcome::Suspended(_)
        ));
        let mut targeting = chooser(&offered);
        let targets = targeting.pending_target_decision().unwrap();
        let land = object_in(&targeting, None, ZoneKind::Battlefield, FOREST);
        assert!(targets.choose_single(Target::Object(land)).is_none());
        let snake = object_in(&targeting, None, ZoneKind::Battlefield, SNAKE);
        let choose = targets.choose_single(Target::Object(snake)).unwrap();
        let mut id = targeting.pending_command_id().unwrap().0;
        assert!(matches!(
            issued(&mut targeting, &mut id, A, &choose),
            MagicOutcome::SuspendedPayment(_)
        ));
        let mut paying = chooser(&targeting);
        let payment = paying.pending_payment().unwrap();
        let growth = object_in(&paying, Some(A), ZoneKind::Graveyard, GROWTH);
        assert_eq!(payment.subject, PaymentSubject::Spell(growth));
        let command = paying.pending_command_id().unwrap();
        let outcome = issued_payment(&mut paying, &payment, command);
        assert!(matches!(outcome, MagicOutcome::Committed(_)));
        assert!(tapped(&paying, FOREST));
        assert!(!tapped(&paying, MOUNTAIN));
        assert_eq!(region(&paying, A, ZoneKind::Graveyard).len(), 1);
        assert_eq!(power(&paying), 2);
        for seat in [A, B] {
            let mut after = root(&paying, seat).expect("spell above the original activation");
            let mut id = 400;
            resolve(&mut after, &mut id);
            assert_eq!(power(&after), 5);
            resolve(&mut after, &mut id);
            assert_eq!(power(&after), 6);
            assert_eq!(region(&after, A, ZoneKind::Graveyard).len(), 2);
        }
    }
}

#[test]
fn graveyard_departure_leaves_no_offer_in_either_root() {
    let mut game = fixture(&[
        (OSKAR, A, ZoneKind::Battlefield),
        (SNAKE, A, ZoneKind::Battlefield),
        (FOREST, A, ZoneKind::Battlefield),
        (GROWTH, A, ZoneKind::Hand),
        (BEAR, A, ZoneKind::Hand),
        (CRYPT, A, ZoneKind::Battlefield),
    ]);
    let mut id = 100;
    discard(&mut game, &mut id);
    let source = object_in(&game, None, ZoneKind::Battlefield, CRYPT);
    let activate = MagicCommand::ActivateAbility {
        activation: AbilityActivation {
            source,
            ability_ordinal: 0,
        },
    };
    let MagicOutcome::Suspended(target) = issued(&mut game, &mut id, A, &activate) else {
        panic!("target a graveyard owner")
    };
    let choice = target.choose_single(Target::Player(A)).unwrap();
    let outcome = issued(&mut game, &mut id, A, &choice);
    if let MagicOutcome::SuspendedPayment(payment) = outcome {
        let command = game.pending_command_id().unwrap();
        let paid = issued_payment(&mut game, &payment, command);
        assert!(matches!(paid, MagicOutcome::Committed(_)));
        id = command.0 + 1;
    } else {
        assert!(matches!(outcome, MagicOutcome::Committed(_)));
    }
    resolve(&mut game, &mut id);
    for viewer in [A, B] {
        let mut after = root(&game, viewer).expect("departed captured card");
        object_in(&after, None, ZoneKind::Exile, GROWTH);
        resolve(&mut after, &mut id);
        assert!(after.open_decision().is_none());
        resolve(&mut after, &mut id);
        assert_eq!(power(&after), 3);
        assert!(!tapped(&after, FOREST));
    }
}

#[test]
fn distinct_values_reduce_only_generic_mana_in_both_roots() {
    for (graveyard, generic) in [
        (vec![], 3),
        (vec![FOREST, ISLAND], 2),
        (vec![BEAR, SNAKE, GROWTH], 1),
        (vec![FOREST, BEAR, GROWTH, CRAB], 0),
    ] {
        let mut rows = vec![
            (OSKAR, A, ZoneKind::Hand),
            (SWAMP, A, ZoneKind::Battlefield),
            (ISLAND, A, ZoneKind::Battlefield),
            (CRAB, B, ZoneKind::Graveyard),
        ];
        rows.extend(std::iter::repeat_n(
            (FOREST, A, ZoneKind::Battlefield),
            generic,
        ));
        rows.extend(graveyard.iter().map(|&card| (card, A, ZoneKind::Graveyard)));
        let initial = fixture(&rows);
        for viewer in [A, B] {
            let mut game = root(&initial, viewer).unwrap();
            let object = object_in(&game, Some(A), ZoneKind::Hand, OSKAR);
            let cast = MagicCommand::CastSpell { object };
            assert!(matches!(
                issued(&mut game, &mut 100, A, &cast),
                MagicOutcome::SuspendedPayment(_)
            ));
            let mut paying = root(&game, A).expect("independent cost calculation");
            let payment = paying.pending_payment().unwrap();
            let command = paying.pending_command_id().unwrap();
            let outcome = issued_payment(&mut paying, &payment, command);
            assert!(matches!(outcome, MagicOutcome::Committed(_)));
            let context = paying.state().active_flow_context().unwrap();
            let spent = context
                .objects()
                .filter(|(_, row)| {
                    matches!(&row.role, ObjectRole::Permanent(permanent) if permanent.tapped)
                })
                .count();
            assert_eq!(spent, generic + 2);
            resolve(&mut paying, &mut 200);
            object_in(&paying, None, ZoneKind::Battlefield, OSKAR);
        }
    }
}

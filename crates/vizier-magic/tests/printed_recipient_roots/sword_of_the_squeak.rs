//! A modifier can count its own recipient by the base values of rule 208.4b.
use crate::common::{issued, issued_payment, pass, view_roundtrip_and_root, wire_pack};
use crate::knight::{cast_target, object_in, resolve, root, tap_mana};
use vizier_core::{MatchId, ObjectId, PlayerId};
use vizier_magic_wire::state::{PhaseKind, ZoneKind};
use vizier_magic_wire::{
    AbilityActivation, MagicCommand, MagicEngine, MagicOutcome, PuzzleCard, PuzzleSetup, Target,
};

const SOURCE: &str = include_str!("sword_of_the_squeak.jsonl");
const A: PlayerId = PlayerId(1);
const B: PlayerId = PlayerId(2);
const SWORD: &str = "6ede28a7-57ea-47d6-a5fb-b0f061da2689";
const MEMNITE: &str = "7663ac7c-1de3-4250-b96a-fae9dbd66a27";
const BEAR: &str = "14c8f55d-d177-4c25-a931-ebeb9e6062a0";
const CRAB: &str = "075fd933-689c-4199-85bd-e7994d936145";
const PIKER: &str = "50608184-90d3-43d2-a221-deb186c78323";
const RAT: &str = "d6ee6cc1-902d-4f56-afa5-6fa4813bfbbc";
const SWAMP: &str = "56719f6a-1a6c-4c0a-8d21-18f7d7350b68";
const ISLAND: &str = "b2c6aa39-2d2a-459c-a555-fb48ba993373";
const FOREST: &str = "b34bb2dc-c1af-4d77-b0b3-a0fb342a5fc6";
const FROG: &str = "74c4c1e2-c50d-4c8f-889a-0d5674dc6d67";
const SERPENT: &str = "822b6d56-939a-42b9-b50c-9a8ba50ec3ad";
const GROWTH: &str = "5748ebf1-24e3-499d-ab7c-c2cebd462a24";

fn setup(layers: bool) -> MagicEngine {
    use ZoneKind::{Battlefield, Hand, Library};
    let pack = wire_pack(SOURCE);
    let mut rows = vec![
        (MEMNITE, A, Battlefield),
        (SWORD, A, Battlefield),
        (BEAR, A, Battlefield),
        (CRAB, A, Battlefield),
        (PIKER, B, Battlefield),
    ];
    if layers {
        rows.extend([(FROG, A, Hand), (SERPENT, A, Hand), (GROWTH, A, Hand)]);
        rows.extend([(ISLAND, A, Battlefield); 4]);
        rows.push((FOREST, A, Battlefield));
    } else {
        rows.push((RAT, A, Hand));
        rows.extend([(SWAMP, A, Battlefield); 3]);
    }
    for player in [A, B] {
        rows.extend([(BEAR, player, Library); 4]);
    }
    let cards = rows
        .into_iter()
        .map(|(oracle, owner, zone)| PuzzleCard {
            definition: pack.id_for_oracle(oracle).unwrap(),
            owner,
            zone,
            tapped: false,
            plus_one_counters: u32::from(oracle == MEMNITE),
            attached_to: (layers && oracle == SWORD).then_some(0),
        })
        .collect();
    let mut game = MagicEngine::new_puzzle(
        MatchId([128; 16]),
        [129; 32],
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
            return game;
        }
        assert!(matches!(
            pass(&mut game, &mut id),
            MagicOutcome::Committed(_)
        ));
    }
}

fn permanent(game: &MagicEngine, oracle: &str) -> ObjectId {
    object_in(game, None, ZoneKind::Battlefield, oracle)
}

fn numbers(game: &MagicEngine, oracle: &str, expected: (i64, i64), base: (i64, i64)) {
    let current = game
        .current_characteristics(permanent(game, oracle))
        .unwrap();
    assert_eq!(current.base_power_toughness(), base);
    assert_eq!(
        (
            current.power.unwrap().get(),
            current.toughness.unwrap().get()
        ),
        expected
    );
}

fn paid(game: &mut MagicEngine, id: &mut u64, outcome: MagicOutcome) {
    let MagicOutcome::SuspendedPayment(payment) = outcome else {
        panic!("expected a payment, got {outcome:?}");
    };
    let command = game.pending_command_id().unwrap();
    assert!(matches!(
        issued_payment(game, &payment, command),
        MagicOutcome::Committed(_)
    ));
    *id = command.0 + 1;
    resolve(game, id);
}

fn equip(game: &mut MagicEngine, id: &mut u64) {
    let command = MagicCommand::ActivateAbility {
        activation: AbilityActivation {
            source: permanent(game, SWORD),
            ability_ordinal: 2,
        },
    };
    let MagicOutcome::Suspended(targets) = issued(game, id, A, &command) else {
        panic!("equip requires a target");
    };
    for excluded in [SWORD, PIKER] {
        let target = Target::Object(permanent(game, excluded));
        assert!(targets.choose_single(target).is_none());
    }
    let target = Target::Object(permanent(game, MEMNITE));
    let choose = targets.choose_single(target).unwrap();
    *id = game.pending_command_id().unwrap().0;
    let outcome = issued(game, id, A, &choose);
    paid(game, id, outcome);
    // Memnite counts once even with a counter and this very bonus. The
    // friendly Crab contributes one and the opposing Piker contributes zero.
    numbers(game, MEMNITE, (4, 4), (1, 1));
}

#[test]
fn equip_and_optional_rat_attachment_continue_from_both_recipients() {
    let game = setup(false);
    for viewer in [A, B] {
        let mut copy = root(&game, viewer).unwrap();
        let mut id = 1000;
        numbers(&copy, MEMNITE, (2, 2), (1, 1));
        equip(&mut copy, &mut id);
        let object = object_in(&copy, Some(A), ZoneKind::Hand, RAT);
        let outcome = issued(&mut copy, &mut id, A, &MagicCommand::CastSpell { object });
        paid(&mut copy, &mut id, outcome);
        numbers(&copy, MEMNITE, (5, 5), (1, 1));
        assert!(matches!(
            pass(&mut copy, &mut id),
            MagicOutcome::Committed(_)
        ));
        // The last pass can commit while leaving the trigger's choice open.
        // Read the live decision before issuing any further commands.
        let outcome = pass(&mut copy, &mut id);
        let live = copy.pending_object_choice_decision().unwrap_or_else(|| {
            panic!("expected attachment choice for {viewer:?}, got {outcome:?}")
        });
        assert!(
            matches!(&outcome, MagicOutcome::Committed(_))
                || matches!(&outcome, MagicOutcome::SuspendedObjectChoice(choice) if choice == &live)
        );
        assert_eq!(live.player, A);
        assert_eq!(live.authority, A);
        assert!(copy.offers_optional_resolution(live.source));
        assert!(copy.resolution_choice_source_matches(live.source, permanent(&copy, SWORD)));
        assert_eq!(live.candidates, [live.source]);
        view_roundtrip_and_root(&copy, B, SWORD, "private attachment decision");
        for accept in [true, false] {
            let mut choice = root(&copy, A).unwrap();
            let pending = choice.pending_object_choice_decision().unwrap();
            assert_eq!(pending.authority, A);
            assert_eq!(pending.player, live.player);
            // The resolving ability is the acceptance marker in each root's
            // own object identities. The entering Rat is already bound.
            assert!(choice.offers_optional_resolution(pending.source));
            assert!(
                choice.resolution_choice_source_matches(pending.source, permanent(&choice, SWORD))
            );
            assert_eq!(pending.candidates, [pending.source]);
            let answer = if accept {
                pending.choose(pending.source).unwrap()
            } else {
                pending.cancel()
            };
            let mut next = choice.pending_command_id().unwrap().0;
            assert!(matches!(
                issued(&mut choice, &mut next, A, &answer),
                MagicOutcome::Committed(_)
            ));
            assert!(choice.pending_object_choice_decision().is_none());
            assert!(choice.pending_command_id().is_none());
            for seat in [A, B] {
                let after = root(&choice, seat).unwrap();
                let (old, new) = if accept { (2, 4) } else { (5, 1) };
                numbers(&after, MEMNITE, (old, old), (1, 1));
                numbers(&after, RAT, (new, new), (1, 1));
            }
        }
    }
}

#[test]
fn base_changes_add_and_remove_a_candidate_while_bonuses_leave_it_counted() {
    let game = setup(true);
    for viewer in [A, B] {
        let mut copy = root(&game, viewer).unwrap();
        let mut id = 1000;
        let bear = permanent(&copy, BEAR);
        numbers(&copy, MEMNITE, (4, 4), (1, 1));
        for (spell, land, cost, base, final_value, host) in [
            (FROG, ISLAND, 2, 1, 1, 5),
            (GROWTH, FOREST, 1, 1, 4, 5),
            (SERPENT, ISLAND, 2, 5, 8, 4),
        ] {
            tap_mana(&mut copy, &mut id, A, land, cost);
            cast_target(&mut copy, &mut id, A, spell, bear);
            resolve(&mut copy, &mut id);
            numbers(&copy, BEAR, (final_value, final_value), (base, base));
            numbers(&copy, MEMNITE, (host, host), (1, 1));
            for seat in [A, B] {
                let after = root(&copy, seat).unwrap();
                numbers(&after, MEMNITE, (host, host), (1, 1));
            }
        }
    }
}

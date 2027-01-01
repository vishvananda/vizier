//! A whole tap is replaced once, before independent mana triggers.
use crate::common::{
    advance_quietly, issued, issued_payment, submit, view_roundtrip_and_root, wire_pack,
};
use crate::knight::{object_in, root};
use vizier_core::{ClientCommandId, MatchId, PlayerId};
use vizier_magic_wire::state::{ManaKind, ManaPick, ZoneKind};
use vizier_magic_wire::{
    MagicCommand, MagicEngine, MagicOutcome, ManaAbilityActivation, PuzzleCard, PuzzleSetup,
};

const SOURCE: &str = include_str!("contamination.jsonl");
const A: PlayerId = PlayerId(1);
const B: PlayerId = PlayerId(2);
const ENCHANTMENT: &str = "4013b4c2-c9ed-4d14-90f0-97214ec1fded";
const FOREST: &str = "b34bb2dc-c1af-4d77-b0b3-a0fb342a5fc6";
const ISLAND: &str = "b2c6aa39-2d2a-459c-a555-fb48ba993373";
const BEARS: &str = "14c8f55d-d177-4c25-a931-ebeb9e6062a0";
const RITUAL: &str = "53f7c868-b03e-4fc2-8dcf-a75bbfa3272b";
const TOMB: &str = "23467047-6dba-4498-b783-1ebc4f74b8c2";
const MULTIPLIER: &str = "a3a8a044-283d-443e-bc40-c2f826d70c22";
const RING: &str = "6ad8011d-3471-4369-9d68-b264cc027487";
const CHAMBER: &str = "046f5783-cc7b-416a-8cf6-2bcef9c2cc1a";
const GROWTH: &str = "706ae742-1807-44b7-a4fa-f2e26f61519a";

fn fixture(extra: &[&str]) -> MagicEngine {
    let pack = wire_pack(SOURCE);
    let mut rows = vec![
        (FOREST, A, ZoneKind::Battlefield),
        (ENCHANTMENT, A, ZoneKind::Battlefield),
    ];
    rows.extend(extra.iter().map(|&oracle| {
        (
            oracle,
            A,
            if oracle == RITUAL {
                ZoneKind::Hand
            } else {
                ZoneKind::Battlefield
            },
        )
    }));
    rows.push((ISLAND, B, ZoneKind::Battlefield));
    rows.extend([
        (FOREST, A, ZoneKind::Library),
        (FOREST, B, ZoneKind::Library),
    ]);
    let cards = rows
        .into_iter()
        .map(|(oracle, owner, zone)| PuzzleCard {
            definition: pack.id_for_oracle(oracle).unwrap(),
            owner,
            zone,
            tapped: false,
            plus_one_counters: 0,
            attached_to: (oracle == GROWTH).then_some(0),
        })
        .collect();
    MagicEngine::new_puzzle(
        MatchId([88; 16]),
        [88; 32],
        pack,
        &PuzzleSetup {
            life: [20, 20],
            cards,
        },
    )
    .unwrap()
}

fn tap(game: &MagicEngine, oracle: &str, mana_kind: Option<ManaPick>) -> MagicCommand {
    MagicCommand::ActivateManaAbility {
        activation: ManaAbilityActivation {
            source: object_in(game, None, ZoneKind::Battlefield, oracle),
            ability_ordinal: if oracle == CHAMBER { 2 } else { 0 },
            mana_kind,
            sacrifice: None,
            counters_removed: None,
        },
    }
}

fn pool(game: &MagicEngine, player: PlayerId) -> Vec<(ManaKind, i64)> {
    game.state().active_instance().players[&player]
        .mana
        .iter()
        .map(|unit| (unit.kind, unit.amount.get()))
        .collect()
}

#[test]
fn both_roots_replace_mixed_output_and_preserve_trigger_and_damage() {
    use ManaKind::{Black, Colorless, Green};
    let game = fixture(&[GROWTH, CHAMBER, TOMB, RING]);
    for viewer in [A, B] {
        let mut copy = root(&game, viewer).unwrap();
        let mut id = 1;
        for oracle in [FOREST, CHAMBER, TOMB, RING] {
            let command = tap(&copy, oracle, None);
            let outcome = issued(&mut copy, &mut id, A, &command);
            assert!(matches!(outcome, MagicOutcome::Committed(_)), "{outcome:?}");
        }
        assert_eq!(
            pool(&copy, A),
            [
                (Black, 1),
                (Green, 1),
                (Black, 1),
                (Black, 1),
                (Colorless, 2)
            ]
        );
        assert_eq!(copy.state().active_instance().players[&A].life.get(), 18);
        assert!(matches!(
            submit(&mut copy, &mut id, A, MagicCommand::PassPriority),
            MagicOutcome::Committed(_)
        ));
        let command = tap(&copy, ISLAND, None);
        assert!(matches!(
            issued(&mut copy, &mut id, B, &command),
            MagicOutcome::Committed(_)
        ));
        assert_eq!(pool(&copy, B), [(Black, 1)]);
        for seat in [A, B] {
            assert_eq!(pool(&root(&copy, seat).unwrap(), B), [(Black, 1)]);
        }
    }
}

#[test]
fn both_roots_choose_distinct_multiplier_orders_and_reject_unknown_amounts() {
    let game = fixture(&[MULTIPLIER, MULTIPLIER]);
    let pick = |amount_index| {
        Some(ManaPick::Replacement {
            kind: ManaKind::Black,
            amount_index,
        })
    };
    for viewer in [A, B] {
        let copy = root(&game, viewer).unwrap();
        for (index, expected) in [(0, 1), (1, 2), (2, 4)] {
            let mut branch = copy.clone();
            let command = tap(&branch, FOREST, pick(index));
            assert!(matches!(
                issued(&mut branch, &mut 1, A, &command),
                MagicOutcome::Committed(_)
            ));
            assert_eq!(pool(&branch, A), [(ManaKind::Black, expected)]);
        }
        for invalid in [None, pick(3), Some(ManaKind::Green.into())] {
            let mut branch = copy.clone();
            let command = tap(&branch, FOREST, invalid);
            assert!(matches!(
                submit(&mut branch, &mut 1, A, command),
                MagicOutcome::Rejected(_)
            ));
            assert_eq!(branch.state(), copy.state());
        }
    }
}

#[test]
fn recipient_payment_uses_black_from_forest() {
    let game = fixture(&[RITUAL]);
    for viewer in [A, B] {
        let mut copy = root(&game, viewer).unwrap();
        let command = MagicCommand::CastSpell {
            object: object_in(&copy, Some(A), ZoneKind::Hand, RITUAL),
        };
        let mut id = 1;
        let MagicOutcome::SuspendedPayment(payment) = issued(&mut copy, &mut id, A, &command)
        else {
            panic!("expected a mana payment")
        };
        for seat in [A, B] {
            view_roundtrip_and_root(&copy, seat, "Contamination", "black payment");
        }
        let command_id = ClientCommandId(copy.pending_command_id().unwrap().0);
        issued_payment(&mut copy, &payment, command_id);
        let mut id = command_id.0 + 1;
        for player in [A, B] {
            assert!(matches!(
                submit(&mut copy, &mut id, player, MagicCommand::PassPriority),
                MagicOutcome::Committed(_)
            ));
        }
        for seat in [A, B] {
            let after = root(&copy, seat).unwrap();
            assert_eq!(pool(&after, A), [(ManaKind::Black, 3)]);
        }
    }
}

#[test]
fn upkeep_continuation_switches_production_only_after_resolution() {
    let mut game = fixture(&[BEARS]);
    let mut id = 1;
    for _ in 0..80 {
        let outcome = advance_quietly(&mut game, &mut id);
        if matches!(outcome, MagicOutcome::SuspendedObjectChoice(_)) {
            break;
        }
        assert!(matches!(outcome, MagicOutcome::Committed(_)), "{outcome:?}");
    }
    let decision = game.pending_object_choice_decision().unwrap();
    assert_eq!(decision.player, A);
    let bear = object_in(&game, None, ZoneKind::Battlefield, BEARS);
    assert_eq!(decision.candidates, [bear]);
    for seat in [A, B] {
        view_roundtrip_and_root(&game, seat, "Contamination", "upkeep sacrifice");
    }
    for paid in [true, false] {
        let mut copy = root(&game, A).unwrap();
        let decision = copy.pending_object_choice_decision().unwrap();
        let bear = object_in(&copy, None, ZoneKind::Battlefield, BEARS);
        let answer = if paid {
            decision.choose(bear).unwrap()
        } else {
            decision.cancel()
        };
        let mut id = copy.pending_command_id().unwrap().0;
        let outcome = issued(&mut copy, &mut id, A, &answer);
        assert!(matches!(outcome, MagicOutcome::Committed(_)), "{outcome:?}");
        let lost = if paid { BEARS } else { ENCHANTMENT };
        let expected = if paid {
            ManaKind::Black
        } else {
            ManaKind::Green
        };
        for viewer in [A, B] {
            let mut resolved = root(&copy, viewer).unwrap();
            object_in(&resolved, Some(A), ZoneKind::Graveyard, lost);
            let command = tap(&resolved, FOREST, None);
            assert!(matches!(
                issued(&mut resolved, &mut 101, A, &command),
                MagicOutcome::Committed(_)
            ));
            assert_eq!(pool(&resolved, A), [(expected, 1)]);
        }
    }
}

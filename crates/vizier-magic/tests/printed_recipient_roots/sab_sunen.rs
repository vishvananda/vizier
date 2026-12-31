//! Printed counter-parity combat restrictions across independent recipient roots.
use crate::common::{issued, pass, submit, wire_pack};
use crate::knight::{object_in, root};
use vizier_core::{MatchId, PlayerId};
use vizier_magic_wire::state::{StepKind, ZoneKind};
use vizier_magic_wire::{
    BlockAssignment, MagicCommand, MagicEngine, MagicOutcome, PuzzleCard, PuzzleSetup,
};

const A: PlayerId = PlayerId(1);
const B: PlayerId = PlayerId(2);
const SAB: &str = "07e15387-f346-4fa0-b556-d1c52d4acc07";
const BEAR: &str = "14c8f55d-d177-4c25-a931-ebeb9e6062a0";

fn fixture(owner: PlayerId, counters: u32) -> MagicEngine {
    let pack = wire_pack(include_str!("sab_sunen-sources.jsonl"));
    let mut cards = vec![
        PuzzleCard {
            definition: pack.id_for_oracle(SAB).unwrap(),
            owner,
            zone: ZoneKind::Battlefield,
            tapped: false,
            plus_one_counters: counters,
            attached_to: None,
        },
        PuzzleCard {
            definition: pack.id_for_oracle(BEAR).unwrap(),
            owner: A,
            zone: ZoneKind::Battlefield,
            tapped: false,
            plus_one_counters: 0,
            attached_to: None,
        },
    ];
    for player in [A, B] {
        for _ in 0..8 {
            cards.push(PuzzleCard {
                definition: pack.id_for_oracle(BEAR).unwrap(),
                owner: player,
                zone: ZoneKind::Library,
                tapped: false,
                plus_one_counters: 0,
                attached_to: None,
            });
        }
    }
    MagicEngine::new_puzzle(
        MatchId([77; 16]),
        [77; 32],
        pack,
        &PuzzleSetup {
            life: [20, 20],
            cards,
        },
    )
    .unwrap()
}

fn advance(game: &mut MagicEngine, id: &mut u64, step: StepKind) {
    for _ in 0..40 {
        if game.state().active_flow_context().unwrap().flow().turn.step == Some(step) {
            return;
        }
        assert!(matches!(pass(game, id), MagicOutcome::Committed(_)));
    }
    panic!("combat step not reached");
}

#[test]
fn sab_sunen_attack_parity_survives_both_recipient_roots() {
    for initial in [0, 1] {
        let mut game = fixture(A, initial);
        let mut id = 1;
        advance(&mut game, &mut id, StepKind::DeclareAttackers);
        for viewer in [A, B] {
            let mut branch = root(&game, viewer).expect("independent recipient root");
            let sab = object_in(&branch, None, ZoneKind::Battlefield, SAB);
            let power = branch
                .current_characteristics(sab)
                .unwrap()
                .power
                .unwrap()
                .get();
            assert_eq!(power, 6 + i64::from(initial));
            let command = MagicCommand::DeclareAttackers {
                attackers: vec![sab],
                defender: B,
                bands: vec![],
                attacker_defenders: vec![],
            };
            let mut action_id = 1000 + u64::from(viewer.0);
            if initial == 0 {
                assert!(matches!(
                    issued(&mut branch, &mut action_id, A, &command),
                    MagicOutcome::Committed(_)
                ));
            } else {
                assert!(matches!(
                    submit(&mut branch, &mut action_id, A, command),
                    MagicOutcome::Rejected(_)
                ));
            }
        }
    }
}

#[test]
fn sab_sunen_block_parity_survives_both_recipient_roots() {
    for counters in [0, 1] {
        let mut game = fixture(B, counters);
        let mut id = 1;
        advance(&mut game, &mut id, StepKind::DeclareAttackers);
        let bear = object_in(&game, None, ZoneKind::Battlefield, BEAR);
        assert!(matches!(
            submit(
                &mut game,
                &mut id,
                A,
                MagicCommand::DeclareAttackers {
                    attackers: vec![bear],
                    defender: B,
                    bands: vec![],
                    attacker_defenders: vec![],
                }
            ),
            MagicOutcome::Committed(_)
        ));
        advance(&mut game, &mut id, StepKind::DeclareBlockers);
        for viewer in [A, B] {
            let mut branch = root(&game, viewer).expect("independent recipient root");
            let sab = object_in(&branch, None, ZoneKind::Battlefield, SAB);
            let bear = object_in(&branch, None, ZoneKind::Battlefield, BEAR);
            let command = MagicCommand::DeclareBlockers {
                blocks: vec![BlockAssignment {
                    blocker: sab,
                    attacker: bear,
                }],
            };
            let mut action_id = 2000 + u64::from(viewer.0);
            if counters == 0 {
                assert!(matches!(
                    issued(&mut branch, &mut action_id, B, &command),
                    MagicOutcome::Committed(_)
                ));
            } else {
                assert!(matches!(
                    submit(&mut branch, &mut action_id, B, command),
                    MagicOutcome::Rejected(_)
                ));
            }
        }
    }
}

#[test]
fn sab_sunen_first_main_placement_precedes_the_parity_draw_in_both_roots() {
    for initial in [0, 1] {
        let original = fixture(A, initial);
        for viewer in [A, B] {
            let mut game = root(&original, viewer).expect("independent recipient root");
            let mut id = 3000 + u64::from(viewer.0);
            let expected_power = 7 + i64::from(initial);
            let mut resolved = false;
            for _ in 0..200 {
                let sab = object_in(&game, None, ZoneKind::Battlefield, SAB);
                if game
                    .current_characteristics(sab)
                    .unwrap()
                    .power
                    .unwrap()
                    .get()
                    == expected_power
                {
                    resolved = true;
                    break;
                }
                let outcome = crate::common::advance_quietly(&mut game, &mut id);
                assert!(
                    matches!(outcome, MagicOutcome::Committed(_)),
                    "turn: {outcome:?}"
                );
            }
            assert!(resolved, "next first-main trigger did not resolve");
            // The next draw step draws one card; the ability draws two more
            // only when the post-placement total is odd.
            assert_eq!(
                crate::common::region(&game, A, ZoneKind::Hand).len(),
                if initial == 0 { 3 } else { 1 }
            );
        }
    }
}

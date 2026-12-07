//! Printed Gift and end-step token copy from independently reconstructed roots.
use crate::common::{finish_payment, pass, submit, wire_pack};
use crate::knight::{object_in, resolve, root, tap_mana};
use vizier_core::{MatchId, ObjectId, PlayerId};
use vizier_magic_wire::state::{PhaseKind, PriorityState, StepKind, ZoneKind};
use vizier_magic_wire::{MagicCommand, MagicEngine, MagicOutcome, PuzzleCard, PuzzleSetup, Target};

const A: PlayerId = PlayerId(1);
const B: PlayerId = PlayerId(2);
const OCTOMANCER: &str = "1cf7e5a0-cc8f-4bf7-9767-2f3bcae26339";
const FOREST: &str = "b34bb2dc-c1af-4d77-b0b3-a0fb342a5fc6";
const ISLAND: &str = "b2c6aa39-2d2a-459c-a555-fb48ba993373";
const ORNITHOPTER: &str = "a3a98bc9-caa0-49b7-951c-fe4e4f54e4ba";
const PLAINS: &str = "bc71ebf6-2056-41f7-be35-b2e5c34afa99";
const ALARM: &str = "5b2364d7-a811-4595-a1b4-224c70555ffa";

fn tokens(game: &MagicEngine) -> Vec<ObjectId> {
    let flow = game.state().active_flow_context().unwrap();
    flow.objects_in(flow.location(ZoneKind::Battlefield, None).unwrap())
        .unwrap()
        .iter()
        .copied()
        .filter(|object| {
            flow.objects()
                .any(|(id, state)| id == *object && state.is_token())
        })
        .collect()
}

fn advance_one(game: &mut MagicEngine, id: &mut u64) -> MagicOutcome {
    let flow = game.state().active_flow_context().unwrap();
    let turn = &flow.flow().turn;
    if turn.step == Some(StepKind::DeclareAttackers)
        && flow.flow().priority == PriorityState::Unavailable
    {
        let attacker = turn.player.active().unwrap();
        let defender = if attacker == A { B } else { A };
        submit(
            game,
            id,
            attacker,
            MagicCommand::DeclareAttackers {
                attackers: vec![],
                defender,
                bands: vec![],
                attacker_defenders: vec![],
            },
        )
    } else {
        pass(game, id)
    }
}

fn setup() -> (MagicEngine, u64) {
    let pack = wire_pack(include_str!("octomancer-sources.jsonl"));
    let mut rows = vec![
        (OCTOMANCER, A, ZoneKind::Hand),
        (FOREST, A, ZoneKind::Battlefield),
        (ORNITHOPTER, B, ZoneKind::Battlefield),
        (ALARM, B, ZoneKind::Hand),
        (PLAINS, B, ZoneKind::Battlefield),
        (PLAINS, B, ZoneKind::Battlefield),
    ];
    rows.extend(std::iter::repeat_n((ISLAND, A, ZoneKind::Battlefield), 4));
    for player in [A, B] {
        rows.extend(std::iter::repeat_n((ISLAND, player, ZoneKind::Library), 5));
    }
    let cards = rows
        .into_iter()
        .map(|(name, owner, zone)| PuzzleCard {
            definition: pack.id_for_oracle(name).unwrap(),
            owner,
            zone,
            tapped: false,
            plus_one_counters: 0,
            attached_to: None,
        })
        .collect();
    let mut game = MagicEngine::new_puzzle(
        MatchId([211; 16]),
        [211; 32],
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
            advance_one(&mut game, &mut id),
            MagicOutcome::Committed(_)
        ));
    }
    tap_mana(&mut game, &mut id, A, FOREST, 1);
    tap_mana(&mut game, &mut id, A, ISLAND, 4);
    let source = object_in(&game, Some(A), ZoneKind::Hand, OCTOMANCER);
    let MagicOutcome::Suspended(gift) = submit(
        &mut game,
        &mut id,
        A,
        MagicCommand::CastSpell { object: source },
    ) else {
        panic!("printed Gift choice")
    };
    assert_eq!(gift.player, A);
    let outcome = submit(
        &mut game,
        &mut id,
        A,
        gift.choose_single(Target::Player(B))
            .expect("opponent receives gift"),
    );
    finish_payment(&mut game, &mut id, outcome);
    for _ in 0..12 {
        if !tokens(&game).is_empty() {
            break;
        }
        assert!(matches!(
            pass(&mut game, &mut id),
            MagicOutcome::Committed(_)
        ));
    }
    let octopus = tokens(&game);
    assert_eq!(octopus.len(), 1, "exactly one promised Octopus");
    let characteristics = game.current_characteristics(octopus[0]).unwrap();
    assert_eq!(characteristics.controller, Some(B));
    assert_eq!(characteristics.power.unwrap().get(), 8);
    assert_eq!(characteristics.toughness.unwrap().get(), 8);
    (game, id)
}

#[test]
fn printed_octomancer_gift_and_end_step_target_in_recipient_roots() {
    let (game, _) = setup();
    for viewer in [A, B] {
        let mut branch = root(&game, viewer).expect("both roots before the end step");
        let mut id = 1000;
        for _ in 0..80 {
            if branch.pending_target_decision().is_some() {
                break;
            }
            let outcome = advance_one(&mut branch, &mut id);
            assert!(
                matches!(
                    outcome,
                    MagicOutcome::Committed(_) | MagicOutcome::Suspended(_)
                ),
                "advance to printed target: {outcome:?}"
            );
        }
        let gift = tokens(&branch);
        assert_eq!(gift.len(), 1);
        let ordinary = object_in(&branch, None, ZoneKind::Battlefield, ORNITHOPTER);
        let choice = branch
            .pending_target_decision()
            .expect("end step copy target");
        assert_eq!(choice.player, A);
        assert!(
            choice.choose_single(Target::Object(ordinary)).is_none(),
            "a nontoken creature is ineligible"
        );
        assert!(
            choice.choose_single(Target::Object(gift[0])).is_some(),
            "the opponent's newly entered token is eligible"
        );
        let mut chooser = root(&branch, A).expect("chooser root retains target eligibility");
        let gift = tokens(&chooser)[0];
        let choice = chooser.pending_target_decision().unwrap();
        let original = chooser.current_characteristics(gift).unwrap();
        let expected_types = original.type_line.clone();
        let mut resume = chooser.pending_command_id().unwrap().0;
        let outcome = submit(
            &mut chooser,
            &mut resume,
            A,
            choice.choose_single(Target::Object(gift)).unwrap(),
        );
        assert!(
            matches!(outcome, MagicOutcome::Committed(_)),
            "target accepted: {outcome:?}"
        );
        resolve(&mut chooser, &mut resume);
        let all = tokens(&chooser);
        assert_eq!(all.len(), 2, "printed trigger creates one copy");
        let copied = all.into_iter().find(|token| *token != gift).unwrap();
        let copied = chooser.current_characteristics(copied).unwrap();
        assert_eq!(copied.controller, Some(A));
        assert_eq!(copied.power.unwrap().get(), 8);
        assert_eq!(copied.toughness.unwrap().get(), 8);
        assert_eq!(copied.type_line, expected_types);
        for observer in [A, B] {
            root(&chooser, observer).expect("copy observable from either recipient root");
        }

        // The old Octopuses remain on the battlefield into B's turn. B's
        // printed spell supplies new tokens on that turn, so a pending target
        // on B's end step proves both the all-player trigger and the cutoff.
        for _ in 0..100 {
            let turn = &chooser.state().active_flow_context().unwrap().flow().turn;
            if turn.player.id() == B
                && turn.phase == PhaseKind::PrecombatMain
                && turn.step.is_none()
            {
                break;
            }
            let outcome = advance_one(&mut chooser, &mut resume);
            assert!(
                matches!(outcome, MagicOutcome::Committed(_)),
                "advance to B: {outcome:?}"
            );
        }
        let old = tokens(&chooser);
        assert_eq!(old.len(), 2);
        tap_mana(&mut chooser, &mut resume, B, PLAINS, 2);
        let alarm = object_in(&chooser, Some(B), ZoneKind::Hand, ALARM);
        let outcome = submit(
            &mut chooser,
            &mut resume,
            B,
            MagicCommand::CastSpell { object: alarm },
        );
        finish_payment(&mut chooser, &mut resume, outcome);
        resolve(&mut chooser, &mut resume);
        let all = tokens(&chooser);
        let new = all
            .into_iter()
            .filter(|token| !old.contains(token))
            .collect::<Vec<_>>();
        assert_eq!(
            new.len(),
            2,
            "printed Raise the Alarm creates two new Soldiers"
        );
        for observer in [A, B] {
            root(&chooser, observer).expect("both roots before B's end step");
        }
        for _ in 0..80 {
            if chooser.pending_target_decision().is_some() {
                break;
            }
            let outcome = advance_one(&mut chooser, &mut resume);
            assert!(
                matches!(
                    outcome,
                    MagicOutcome::Committed(_) | MagicOutcome::Suspended(_)
                ),
                "advance to B end step: {outcome:?}"
            );
        }
        let choice = chooser
            .pending_target_decision()
            .expect("A chooses on B's end step");
        assert_eq!(choice.player, A);
        for token in old {
            assert!(
                choice.choose_single(Target::Object(token)).is_none(),
                "previous-turn token is too old"
            );
        }
        for token in new {
            assert!(
                choice.choose_single(Target::Object(token)).is_some(),
                "new opposing Soldier is eligible"
            );
        }
    }
}

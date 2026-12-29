//! Printed split-face payment with a matching card in the graveyard.
use crate::common::{
    finish_payment, issued, issued_payment, pass, region, submit, view_roundtrip_and_root,
    wire_pack,
};
use crate::knight::{object_in, resolve, root, tap_mana};
use vizier_core::{ClientCommandId, MatchId, PlayerId};
use vizier_magic_wire::state::{ModeId, ObjectRole, PhaseKind, ZoneKind};
use vizier_magic_wire::{
    CommandRejection, MagicCommand, MagicEngine, MagicOutcome, ManaPaymentChoice, PuzzleCard,
    PuzzleSetup, SimulationError, Target, ViewerProjection,
};

const A: PlayerId = PlayerId(1);
const B: PlayerId = PlayerId(2);
const LOCKET: &str = "bfbfa8c1-5b03-40bb-8a4c-aedb768cb023";
const SPLIT: &str = "5af2689d-c45c-4d45-b6a9-f32e8410b336";
const THOPTER: &str = "a3a98bc9-caa0-49b7-951c-fe4e4f54e4ba";
const FOREST: &str = "b34bb2dc-c1af-4d77-b0b3-a0fb342a5fc6";
const ISLAND: &str = "b2c6aa39-2d2a-459c-a555-fb48ba993373";

fn fixture(locket: bool, matching: bool, blue: bool) -> (MagicEngine, u64) {
    fixture_with(locket, matching, blue, Opening::Single(SPLIT))
}

#[derive(Clone, Copy)]
enum Opening {
    Single(&'static str),
    TwoSplits,
}

fn fixture_with(locket: bool, matching: bool, blue: bool, opening: Opening) -> (MagicEngine, u64) {
    let pack = wire_pack(include_str!("locket-split-sources.jsonl"));
    let (hand, sequential) = match opening {
        Opening::Single(name) => (name, false),
        Opening::TwoSplits => (SPLIT, true),
    };
    let mut rows = vec![
        (hand, A, ZoneKind::Hand),
        (THOPTER, B, ZoneKind::Battlefield),
        (FOREST, A, ZoneKind::Battlefield),
        (FOREST, A, ZoneKind::Battlefield),
    ];
    if sequential {
        rows.push((SPLIT, A, ZoneKind::Hand));
        rows.push((THOPTER, B, ZoneKind::Battlefield));
        rows.extend(std::iter::repeat_n((FOREST, A, ZoneKind::Battlefield), 3));
    }
    if locket {
        rows.push((LOCKET, A, ZoneKind::Battlefield));
    }
    if matching {
        rows.push((SPLIT, A, ZoneKind::Graveyard));
    }
    if blue {
        rows.push((ISLAND, A, ZoneKind::Battlefield));
    }
    for player in [A, B] {
        rows.extend(std::iter::repeat_n((ISLAND, player, ZoneKind::Library), 4));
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
        MatchId([186; 16]),
        [186; 32],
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
            break;
        }
        assert!(matches!(
            pass(&mut game, &mut id),
            MagicOutcome::Committed(_)
        ));
    }
    (game, id)
}

fn act(
    game: &mut MagicEngine,
    id: &mut u64,
    command: MagicCommand,
    recipient: bool,
) -> MagicOutcome {
    if recipient {
        issued(game, id, A, &command)
    } else {
        submit(game, id, A, command)
    }
}

fn cast_face(game: &mut MagicEngine, id: &mut u64, recipient: bool, face: u32, paid: i64) {
    let spell = object_in(game, Some(A), ZoneKind::Hand, SPLIT);
    let MagicOutcome::SuspendedModes(modes) = act(
        game,
        id,
        MagicCommand::CastSpell { object: spell },
        recipient,
    ) else {
        panic!("split choice")
    };
    assert_eq!(modes.authority, A);
    assert!(modes.choose_one(ModeId(face)).is_some());
    for viewer in [A, B] {
        view_roundtrip_and_root(game, viewer, "locket-split", "split choice");
    }
    if recipient {
        *game = root(game, A).expect("face authority root");
    }
    let modes = game.pending_mode_decision().unwrap();
    *id = game.pending_command_id().unwrap().0;
    let MagicOutcome::Suspended(targets) =
        act(game, id, modes.choose_one(ModeId(face)).unwrap(), recipient)
    else {
        panic!("target choice")
    };
    assert_eq!(targets.authority, A);
    for viewer in [A, B] {
        view_roundtrip_and_root(game, viewer, "locket-split", "target choice");
    }
    if recipient {
        *game = root(game, A).expect("target authority root");
    }
    let target = object_in(game, None, ZoneKind::Battlefield, THOPTER);
    let choice = game
        .pending_target_decision()
        .unwrap()
        .choose_single(Target::Object(target))
        .unwrap();
    *id = game.pending_command_id().unwrap().0;
    let outcome = act(game, id, choice, recipient);
    match outcome {
        MagicOutcome::SuspendedPayment(payment) => {
            for viewer in [A, B] {
                view_roundtrip_and_root(game, viewer, "locket-split", "payment");
            }
            if recipient {
                *game = root(game, A).expect("payment authority root");
                let payment = game.pending_payment().unwrap();
                let command = game.pending_command_id().unwrap();
                assert!(matches!(
                    issued_payment(game, &payment, ClientCommandId(command.0)),
                    MagicOutcome::Committed(_)
                ));
                *id = command.0 + 1;
            } else {
                finish_payment(game, id, MagicOutcome::SuspendedPayment(payment));
            }
        }
        MagicOutcome::Committed(_) => {}
        other => panic!("payment: {other:?}"),
    }
    let object = object_in(game, None, ZoneKind::Stack, SPLIT);
    let flow = game.state().active_flow_context().unwrap();
    let object = flow.objects().find(|(id, _)| *id == object).unwrap().1;
    let ObjectRole::Spell(spell) = &object.role else {
        panic!("spell on stack")
    };
    assert_eq!(
        spell
            .payment
            .payments
            .iter()
            .map(|entry| entry.amount.get())
            .sum::<i64>(),
        paid
    );
    for viewer in [A, B] {
        assert_eq!(
            game.project(viewer).stack.last().unwrap().split_face_index,
            Some(face - 1)
        );
        view_roundtrip_and_root(game, viewer, "locket-split", "paid spell");
    }
}

// A binding alone is not a legality check. Follow the actual cast and face
// choice until the engine refuses the unpaid cost or omits the face.
fn assert_reality_unpayable(game: &mut MagicEngine, id: &mut u64, recipient: bool) {
    let spell = object_in(game, Some(A), ZoneKind::Hand, SPLIT);
    let cast = MagicCommand::CastSpell { object: spell };
    if recipient {
        let mut projection = ViewerProjection::for_player_view(A, 7);
        match game.player_view_action_for_command(&mut projection, A, &cast) {
            // The source must be in the issued cast menu. An unaffordable
            // split card has no such offer in this position.
            Err(SimulationError::InvalidAction) => return,
            Ok(_) => {}
            Err(error) => panic!("cast offer unavailable: {error:?}"),
        }
    }
    let outcome = act(game, id, cast, recipient);
    let outcome = match outcome {
        MagicOutcome::Rejected(CommandRejection::CannotPay) => return,
        MagicOutcome::SuspendedModes(modes) => {
            let Some(choice) = modes.choose_one(ModeId(2)) else {
                return;
            };
            *id = game.pending_command_id().unwrap().0;
            act(game, id, choice, recipient)
        }
        other => panic!("expected cast refusal or face choice: {other:?}"),
    };
    let outcome = match outcome {
        MagicOutcome::Rejected(CommandRejection::CannotPay) => return,
        MagicOutcome::Suspended(targets) => {
            let target = object_in(game, None, ZoneKind::Battlefield, THOPTER);
            let choice = targets.choose_single(Target::Object(target)).unwrap();
            *id = game.pending_command_id().unwrap().0;
            act(game, id, choice, recipient)
        }
        other => panic!("expected cost refusal or target choice: {other:?}"),
    };
    match outcome {
        MagicOutcome::Rejected(CommandRejection::CannotPay) => {}
        MagicOutcome::SuspendedPayment(payment) => {
            *id = game.pending_command_id().unwrap().0;
            let choice = MagicCommand::ChoosePayment {
                decision_id: payment.id,
                decision_revision: payment.expected_revision,
                choice: ManaPaymentChoice::auto_pay(),
            };
            let outcome = act(game, id, choice, recipient);
            assert!(
                matches!(outcome, MagicOutcome::Rejected(CommandRejection::CannotPay)),
                "a real payment attempt must fail: {outcome:?}"
            );
        }
        other => panic!("insufficient mana must not cast Reality: {other:?}"),
    }
}

#[test]
fn printed_split_selected_face_and_graveyard_names_set_the_issued_price() {
    for (locket, matching, expected) in [
        (true, true, true),
        (true, false, false),
        (false, true, false),
    ] {
        let (mut game, mut id) = fixture(locket, matching, false);
        tap_mana(&mut game, &mut id, A, FOREST, 2);
        for viewer in [A, B] {
            view_roundtrip_and_root(&game, viewer, "locket-split", "before cast");
        }
        let mut native = game.clone();
        let mut native_id = id;
        if expected {
            cast_face(&mut native, &mut native_id, false, 2, 2);
        } else {
            assert_reality_unpayable(&mut native, &mut native_id, false);
        }
        for viewer in [A, B] {
            let mut independent = root(&game, viewer).expect("independent cast root");
            let mut next = 2000 + u64::from(viewer.0) * 100;
            if expected {
                cast_face(&mut independent, &mut next, true, 2, 2);
            } else {
                assert_reality_unpayable(&mut independent, &mut next, true);
            }
        }
    }
}

#[test]
fn printed_other_split_face_keeps_its_colored_price() {
    let (mut game, mut id) = fixture(true, true, true);
    tap_mana(&mut game, &mut id, A, ISLAND, 1);
    let mut native = game.clone();
    let mut native_id = id;
    cast_face(&mut native, &mut native_id, false, 1, 1);
    for viewer in [A, B] {
        let mut independent = root(&game, viewer).expect("independent cast root");
        let mut next = 4000 + u64::from(viewer.0) * 100;
        cast_face(&mut independent, &mut next, true, 1, 1);
    }
}

#[test]
fn printed_split_two_distinct_casts_change_the_actual_paid_price() {
    let (mut game, mut id) = fixture_with(true, false, false, Opening::TwoSplits);
    tap_mana(&mut game, &mut id, A, FOREST, 5);
    let play = |mut branch: MagicEngine, mut next: u64, recipient: bool| {
        cast_face(&mut branch, &mut next, recipient, 2, 3);
        resolve(&mut branch, &mut next);
        let first_arrival = object_in(&branch, Some(A), ZoneKind::Graveyard, SPLIT);
        let second_card = object_in(&branch, Some(A), ZoneKind::Hand, SPLIT);
        assert_ne!(first_arrival, second_card);
        for viewer in [A, B] {
            view_roundtrip_and_root(&branch, viewer, "locket-split", "first card in graveyard");
        }
        cast_face(&mut branch, &mut next, recipient, 2, 2);
        // Reconstructed roots assign their own object generations. The first
        // resolved split card is the only card in this graveyard; verify it
        // is still there without comparing IDs from different roots.
        let retained = object_in(&branch, Some(A), ZoneKind::Graveyard, SPLIT);
        assert_eq!(region(&branch, A, ZoneKind::Graveyard), vec![retained]);
        if !recipient {
            assert_eq!(retained, first_arrival);
        }
        resolve(&mut branch, &mut next);
    };
    play(game.clone(), id, false);
    for viewer in [A, B] {
        play(
            root(&game, viewer).expect("independent sequential root"),
            6000 + u64::from(viewer.0) * 100,
            true,
        );
    }
}

#[test]
fn printed_split_opponent_cannot_observe_or_issue_hidden_hand_choice() {
    let (game, _) = fixture_with(true, false, false, Opening::Single(SPLIT));
    let (twin, _) = fixture_with(true, false, false, Opening::Single(THOPTER));
    assert_eq!(
        game.semantic_reference_graph(B).unwrap(),
        twin.semantic_reference_graph(B).unwrap()
    );
    for viewer in [A, B] {
        view_roundtrip_and_root(&game, viewer, "locket-split", "private hand");
    }
    let observer = root(&game, B).expect("observer root");
    let card = object_in(&observer, Some(A), ZoneKind::Hand, SPLIT);
    assert!(
        observer
            .player_view_action_for_command(
                &mut ViewerProjection::for_player_view(B, 7),
                B,
                &MagicCommand::CastSpell { object: card },
            )
            .is_err()
    );
}

//! Cast Through Time grants a spell Rebound; its earned delayed trigger is independent of the provider.
use crate::common::{finish_payment, pass, submit, view_roundtrip_and_root, wire_pack};
use crate::knight::{cast_target, object_in, resolve, root, tap_mana};
use vizier_core::{MatchId, PlayerId};
use vizier_magic_wire::state::{PhaseKind, PriorityState, StepKind, ZoneKind};
use vizier_magic_wire::{MagicCommand, MagicEngine, MagicOutcome, PuzzleCard, PuzzleSetup, Target};

const A: PlayerId = PlayerId(1);
const B: PlayerId = PlayerId(2);
const GRANT: &str = "0a911cb2-caae-4378-bf09-1c5b0751dd35";
const STREAM: &str = "9eb2912d-2130-49f2-9529-b58fa5a97a15";
const DISENCHANT: &str = "a7e97fa9-4b72-4548-b854-5be5f18a6f1a";
const FOREST: &str = "b34bb2dc-c1af-4d77-b0b3-a0fb342a5fc6";
const PLAINS: &str = "bc71ebf6-2056-41f7-be35-b2e5c34afa99";
const SOURCES: &str = include_str!("cast_through_time_sources.jsonl");

fn fixture(grant_owner: PlayerId) -> (MagicEngine, u64) {
    let pack = wire_pack(SOURCES);
    let mut rows = vec![
        (GRANT, grant_owner, ZoneKind::Battlefield),
        (STREAM, A, ZoneKind::Hand),
        (DISENCHANT, B, ZoneKind::Hand),
    ];
    rows.extend(std::iter::repeat_n((FOREST, A, ZoneKind::Battlefield), 3));
    rows.extend(std::iter::repeat_n((PLAINS, B, ZoneKind::Battlefield), 2));
    for player in [A, B] {
        rows.extend(std::iter::repeat_n((FOREST, player, ZoneKind::Library), 6));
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
        MatchId([139; 16]),
        [139; 32],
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
        || game
            .state()
            .active_flow_context()
            .unwrap()
            .flow()
            .turn
            .step
            .is_some()
    {
        assert!(matches!(
            pass(&mut game, &mut id),
            MagicOutcome::Committed(_)
        ));
    }
    tap_mana(&mut game, &mut id, A, FOREST, 3);
    (game, id)
}

/// Complete the real spell's variable, target and payment in the order requested by the engine.
fn finish_stream(game: &mut MagicEngine, id: &mut u64, mut outcome: MagicOutcome, x: i64) {
    let mut saw_x = false;
    let mut saw_target = false;
    loop {
        outcome = match outcome {
            MagicOutcome::SuspendedVariables(choice) => {
                assert!(!saw_x);
                saw_x = true;
                if x == 0 {
                    assert!(
                        choice.choose_x(1.into()).is_none(),
                        "free rebound fixes X at zero"
                    );
                }
                *id = game.pending_command_id().expect("variable command").0;
                submit(game, id, A, choice.choose_x(x.into()).expect("funded X"))
            }
            MagicOutcome::Suspended(choice) => {
                assert!(!saw_target);
                saw_target = true;
                *id = game.pending_command_id().expect("target command").0;
                submit(
                    game,
                    id,
                    A,
                    choice
                        .choose_single(Target::Player(A))
                        .expect("player target"),
                )
            }
            MagicOutcome::SuspendedPayment(payment) => {
                finish_payment(game, id, MagicOutcome::SuspendedPayment(payment));
                break;
            }
            MagicOutcome::Committed(_) => break,
            other => panic!("Stream continuation: {other:?}"),
        };
    }
    assert!(saw_x, "the X choice must really be exercised");
    assert!(saw_target, "the printed player target must be chosen");
}

fn cast_stream(game: &mut MagicEngine, id: &mut u64) {
    let stream = object_in(game, Some(A), ZoneKind::Hand, STREAM);
    let outcome = submit(game, id, A, MagicCommand::CastSpell { object: stream });
    finish_stream(game, id, outcome, 2);
}

/// B receives priority and pays the real {1}{W} to destroy the exact provider.
fn remove_provider(game: &mut MagicEngine, id: &mut u64) {
    assert!(matches!(pass(game, id), MagicOutcome::Committed(_)));
    tap_mana(game, id, B, PLAINS, 2);
    let source = object_in(game, None, ZoneKind::Battlefield, GRANT);
    cast_target(game, id, B, DISENCHANT, source);
    resolve(game, id);
    object_in(game, Some(A), ZoneKind::Graveyard, GRANT);
}

fn run_to_rebound_choice(game: &mut MagicEngine, id: &mut u64) {
    for _ in 0..120 {
        let context = game.state().active_flow_context().unwrap();
        let flow = context.flow();
        if flow.turn.step == Some(StepKind::DeclareAttackers)
            && flow.priority == PriorityState::Unavailable
        {
            let attacker = flow.turn.player.active().unwrap();
            let defender = if attacker == A { B } else { A };
            assert!(matches!(
                submit(
                    game,
                    id,
                    attacker,
                    MagicCommand::DeclareAttackers {
                        attackers: Vec::new(),
                        defender,
                        bands: Vec::new(),
                        attacker_defenders: Vec::new(),
                    },
                ),
                MagicOutcome::Committed(_)
            ));
            continue;
        }
        match pass(game, id) {
            MagicOutcome::Committed(_) => {}
            MagicOutcome::SuspendedObjectChoice(choice) => {
                assert_eq!(choice.player, A);
                let card = object_in(game, None, ZoneKind::Exile, STREAM);
                assert_eq!(choice.candidates, vec![card]);
                view_roundtrip_and_root(game, A, "cast-through-time", "rebound-choice");
                view_roundtrip_and_root(game, B, "cast-through-time", "rebound-choice");
                let mut resumed = root(game, A).expect("acting recipient can resume rebound");
                let mut command = resumed.pending_command_id().expect("rebound command").0;
                let pending = resumed
                    .pending_object_choice_decision()
                    .expect("restored choice");
                let card = object_in(&resumed, None, ZoneKind::Exile, STREAM);
                let outcome = submit(&mut resumed, &mut command, A, pending.choose(card).unwrap());
                assert!(matches!(outcome, MagicOutcome::SuspendedVariables(_)));
                for recipient in [A, B] {
                    view_roundtrip_and_root(&resumed, recipient, "cast-through-time", "rebound-x");
                }
                let mut announcing = root(&resumed, A).expect("independent root for rebound X");
                let mut command = announcing
                    .pending_command_id()
                    .expect("rebound X command")
                    .0;
                let variable = announcing
                    .pending_variable_decision()
                    .expect("restored rebound X");
                finish_stream(
                    &mut announcing,
                    &mut command,
                    MagicOutcome::SuspendedVariables(variable),
                    0,
                );
                resolve(&mut announcing, &mut command);
                assert_eq!(
                    announcing.state().root_instance().players[&A].life.get(),
                    22
                );
                object_in(&announcing, Some(A), ZoneKind::Graveyard, STREAM);
                return;
            }
            other => panic!("unexpected action advancing to next upkeep: {other:?}"),
        }
    }
    panic!("no rebound choice at the next upkeep");
}

#[test]
fn printed_granted_rebound_x_and_provider_departure_survive_recipient_roots() {
    // Two roots independently execute the full paid cast and provider departure.
    let (initial, _) = fixture(A);
    for viewer in [A, B] {
        let mut game = root(&initial, viewer).expect("independent initial root");
        let mut id = 1000 + u64::from(viewer.0) * 100;
        cast_stream(&mut game, &mut id);
        resolve(&mut game, &mut id);
        assert_eq!(game.state().root_instance().players[&A].life.get(), 22);
        object_in(&game, None, ZoneKind::Exile, STREAM);
        remove_provider(&mut game, &mut id);
        for recipient in [A, B] {
            view_roundtrip_and_root(&game, recipient, "cast-through-time", "provider-gone");
            let mut after = root(&game, recipient).expect("earned rebound root");
            let mut after_id = 3000 + u64::from(recipient.0) * 100;
            run_to_rebound_choice(&mut after, &mut after_id);
        }
    }

    // Removing the grant while Stream is still on the stack prevents rebound.
    let (mut before, mut id) = fixture(A);
    cast_stream(&mut before, &mut id);
    remove_provider(&mut before, &mut id);
    for viewer in [A, B] {
        let mut copy = root(&before, viewer).expect("root after removal before resolution");
        let mut command = 5000 + u64::from(viewer.0) * 100;
        resolve(&mut copy, &mut command);
        object_in(&copy, Some(A), ZoneKind::Graveyard, STREAM);
        assert!(
            copy.state()
                .active_flow_context()
                .unwrap()
                .objects_in(
                    copy.state()
                        .active_flow_context()
                        .unwrap()
                        .location(ZoneKind::Exile, None)
                        .unwrap()
                )
                .unwrap()
                .is_empty()
        );
        assert_eq!(copy.state().root_instance().players[&A].life.get(), 22);
    }

    // The opponent's provider must never grant A's spell Rebound.
    let (opposing, _) = fixture(B);
    for viewer in [A, B] {
        let mut copy = root(&opposing, viewer).expect("opponent source root");
        let mut command = 6000 + u64::from(viewer.0) * 100;
        cast_stream(&mut copy, &mut command);
        resolve(&mut copy, &mut command);
        object_in(&copy, Some(A), ZoneKind::Graveyard, STREAM);
        assert!(
            copy.state()
                .active_flow_context()
                .unwrap()
                .objects_in(
                    copy.state()
                        .active_flow_context()
                        .unwrap()
                        .location(ZoneKind::Exile, None)
                        .unwrap()
                )
                .unwrap()
                .is_empty()
        );
    }
}

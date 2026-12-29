#![forbid(clippy::wildcard_enum_match_arm)]
//! Printed counter-then-optional tap-state activation in independent roots.
use crate::common::{finish_payment, pass, submit, view_roundtrip_and_root, wire_pack};
use crate::knight::{object_in, root, root_with_graph, tap_mana};
use vizier_core::{ActorId, ClientCommandId, MatchId, PlayerId, StateRevision};
use vizier_magic_wire::state::{DecisionValue, ObjectRole, PhaseKind, ZoneKind};
use vizier_magic_wire::{
    AbilityActivation, MagicCommand, MagicEngine, MagicOutcome, PuzzleCard, PuzzleSetup,
    SimulationError, Target, TargetSelection, ViewerProjection,
};

const A: PlayerId = PlayerId(1);
const B: PlayerId = PlayerId(2);
const ANATOMIST: &str = "7719fd5d-c9dc-49b8-87b4-24f7d42af62f";
const BEAR: &str = "14c8f55d-d177-4c25-a931-ebeb9e6062a0";
const ISLAND: &str = "b2c6aa39-2d2a-459c-a555-fb48ba993373";
const UNSUMMON: &str = "837182db-1bf3-4a2c-bd01-1af9d9873561";
const SOURCES: &str = include_str!("anatomist-sources.jsonl");

fn opponent(player: PlayerId) -> PlayerId {
    if player == A { B } else { A }
}

fn on_stack(controller: PlayerId, initially_tapped: bool) -> (MagicEngine, u64) {
    let pack = wire_pack(SOURCES);
    let mut rows = vec![
        (ANATOMIST, controller, ZoneKind::Battlefield, false),
        (
            BEAR,
            opponent(controller),
            ZoneKind::Battlefield,
            initially_tapped,
        ),
        (BEAR, A, ZoneKind::Hand, false),
        (ISLAND, B, ZoneKind::Hand, false),
        (UNSUMMON, B, ZoneKind::Hand, false),
        (ISLAND, B, ZoneKind::Battlefield, false),
    ];
    rows.extend(std::iter::repeat_n(
        (ISLAND, controller, ZoneKind::Battlefield, false),
        3,
    ));
    for player in [A, B] {
        rows.extend(std::iter::repeat_n(
            (ISLAND, player, ZoneKind::Library, false),
            4,
        ));
    }
    let cards = rows
        .into_iter()
        .map(|(oracle, owner, zone, tapped)| PuzzleCard {
            definition: pack.id_for_oracle(oracle).unwrap(),
            owner,
            zone,
            tapped,
            plus_one_counters: 0,
            attached_to: None,
        })
        .collect();
    let mut game = MagicEngine::new_puzzle(
        MatchId([219; 16]),
        [219; 32],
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
    if controller == B {
        assert!(matches!(
            pass(&mut game, &mut id),
            MagicOutcome::Committed(_)
        ));
    }
    tap_mana(&mut game, &mut id, controller, ISLAND, 3);
    let source = object_in(&game, None, ZoneKind::Battlefield, ANATOMIST);
    let target = object_in(&game, None, ZoneKind::Battlefield, BEAR);
    let mut wrong_priority = game.clone();
    let mut wrong_id = id;
    assert!(
        matches!(
            submit(
                &mut wrong_priority,
                &mut wrong_id,
                opponent(controller),
                MagicCommand::ActivateAbility {
                    activation: AbilityActivation {
                        source,
                        ability_ordinal: 0
                    }
                }
            ),
            MagicOutcome::Rejected(_)
        ),
        "only the priority holder may activate"
    );
    let MagicOutcome::Suspended(choice) = submit(
        &mut game,
        &mut id,
        controller,
        MagicCommand::ActivateAbility {
            activation: AbilityActivation {
                source,
                ability_ordinal: 0,
            },
        },
    ) else {
        panic!("printed target choice")
    };
    let land = object_in(&game, None, ZoneKind::Battlefield, ISLAND);
    let forged = MagicCommand::ChooseTargets {
        decision_id: choice.id,
        decision_revision: choice.expected_revision,
        groups: vec![TargetSelection {
            group_id: choice.groups[0].id,
            targets: vec![Target::Object(land)],
            divisions: Vec::new(),
        }],
    };
    assert!(
        matches!(
            submit(&mut game, &mut id, controller, forged),
            MagicOutcome::Rejected(_)
        ),
        "a land is not a creature target"
    );
    for viewer in [A, B] {
        view_roundtrip_and_root(&game, viewer, "anatomist", "target choice");
    }
    let outcome = submit(
        &mut game,
        &mut id,
        controller,
        choice.choose_single(Target::Object(target)).unwrap(),
    );
    finish_payment(&mut game, &mut id, outcome);
    let flow = game.state().active_flow_context().unwrap();
    let source_state = flow.objects().find(|(id, _)| *id == source).unwrap().1;
    assert!(
        matches!(&source_state.role, ObjectRole::Permanent(permanent) if permanent.tapped),
        "the printed tap cost was paid"
    );
    for viewer in [A, B] {
        view_roundtrip_and_root(&game, viewer, "anatomist", "paid activation on stack");
    }
    (game, id)
}

fn pending(controller: PlayerId, initially_tapped: bool) -> MagicEngine {
    let (mut game, mut id) = on_stack(controller, initially_tapped);
    for _ in 0..4 {
        if game.pending_value_decision().is_some() {
            return game;
        }
        let _ = pass(&mut game, &mut id);
    }
    panic!("counter followed by tap-state decision")
}

fn target_state(game: &MagicEngine) -> (i64, bool) {
    let target = object_in(game, None, ZoneKind::Battlefield, BEAR);
    let power = game
        .current_characteristics(target)
        .unwrap()
        .power
        .unwrap()
        .get();
    let flow = game.state().active_flow_context().unwrap();
    let row = flow.objects().find(|(id, _)| *id == target).unwrap().1;
    let ObjectRole::Permanent(permanent) = &row.role else {
        panic!("bear permanent")
    };
    (power, permanent.tapped)
}

fn answer(game: &mut MagicEngine, player: PlayerId, value: bool) -> MagicOutcome {
    let pending = game
        .pending_value_decision()
        .expect("issued Boolean decision");
    assert_eq!(pending.authority, player);
    let command = MagicCommand::ChooseValue {
        decision_id: pending.id,
        decision_revision: pending.expected_revision,
        value: DecisionValue::Bool(value),
    };
    let issued = game.player_view_fence();
    let mut projection = ViewerProjection::for_player_view(player, 7);
    let action = game
        .player_view_action_for_command(&mut projection, player, &command)
        .expect("issued chooser capability");
    let encoded = vizier_magic_wire::encode_recipient_action(&action);
    let decoded = vizier_magic_wire::decode_recipient_action(&encoded).unwrap();
    assert_eq!(decoded, action);
    assert!(
        game.player_view_dispatch_at(
            &issued,
            &mut ViewerProjection::for_player_view(opponent(player), 7),
            &decoded,
            ActorId(100 + u64::from(opponent(player).0)),
            ClientCommandId(1)
        )
        .is_err()
    );
    let command_id = game.pending_command_id().unwrap();
    let (meta, bound) = game
        .player_view_dispatch_at(
            &issued,
            &mut projection,
            &decoded,
            ActorId(100 + u64::from(player.0)),
            command_id,
        )
        .expect("chooser dispatches issued capability");
    assert_eq!(bound, command);
    let outcome = game.submit(meta, bound);
    let before = game.state().clone();
    let current = game.player_view_fence();
    assert!(current != issued, "answer must advance the issued choice");
    assert!(
        game.player_view_dispatch_at(
            &issued,
            &mut projection,
            &decoded,
            ActorId(100 + u64::from(player.0)),
            command_id
        )
        .is_err(),
        "stale decision capability"
    );
    assert_eq!(game.state(), &before);
    assert!(current == game.player_view_fence());
    outcome
}

fn reject_forged_choice(game: &MagicEngine, player: PlayerId) {
    let pending = game.pending_value_decision().unwrap();
    let before = game.state().clone();
    for (actor, revision, value) in [
        (
            opponent(player),
            pending.expected_revision,
            DecisionValue::Bool(true),
        ),
        (
            player,
            StateRevision(pending.expected_revision.0 + 1),
            DecisionValue::Bool(true),
        ),
        (
            player,
            pending.expected_revision,
            DecisionValue::Player(player),
        ),
    ] {
        let command = MagicCommand::ChooseValue {
            decision_id: pending.id,
            decision_revision: revision,
            value,
        };
        assert!(
            game.player_view_action_for_command(
                &mut ViewerProjection::for_player_view(actor, 7),
                actor,
                &command
            )
            .is_err(),
            "forged choice cannot bind a recipient capability"
        );
        let mut branch = game.clone();
        let mut id = branch.pending_command_id().unwrap().0;
        assert!(matches!(
            submit(&mut branch, &mut id, actor, command),
            MagicOutcome::Rejected(_)
        ));
        assert_eq!(
            branch.state(),
            &before,
            "rejection leaves the root unchanged"
        );
    }
    assert!(
        root_with_graph(game, player, |graph| {
            graph.decision_control.as_mut().unwrap().authority = opponent(player);
        })
        .is_err(),
        "a forged authority cannot build an executable root"
    );
    assert!(
        root_with_graph(game, player, |graph| {
            graph.decision_control.as_mut().unwrap().subject = opponent(player);
        })
        .is_err(),
        "a forged subject cannot build an executable root"
    );
}

fn assert_labels(game: &MagicEngine, player: PlayerId, yes: &str, no: &str) {
    let view = game.project_with(&mut ViewerProjection::for_player_view(player, 7));
    let choice = view.value_choice.expect("visible chooser prompt");
    assert_eq!(choice.candidates.len(), 2);
    assert_eq!(choice.labels.len(), 2);
    for (value, label) in [(true, yes), (false, no)] {
        let index = choice
            .candidates
            .iter()
            .position(|candidate| *candidate == DecisionValue::Bool(value))
            .expect("both Boolean answers must be offered");
        assert_eq!(choice.labels[index], label);
    }
    assert!(
        game.project_with(&mut ViewerProjection::for_player_view(opponent(player), 7))
            .value_choice
            .is_none()
    );
}

#[test]
fn printed_anatomist_commits_counter_once_and_resumes_both_chooser_roots() {
    for controller in [A, B] {
        for (initially_tapped, first, second, final_tapped) in [
            (false, true, None, true),
            (true, false, Some(true), false),
            (true, false, Some(false), true),
        ] {
            let native = pending(controller, initially_tapped);
            assert_eq!(
                target_state(&native),
                (1, initially_tapped),
                "counter before choice"
            );
            for viewer in [A, B] {
                view_roundtrip_and_root(&native, viewer, "anatomist", "first Boolean");
            }
            assert!(matches!(
                root(&native, opponent(controller)),
                Err(SimulationError::IncompleteKnowledge)
            ));
            let mut rebuilt = root(&native, controller).expect("chooser's serialized root");
            assert_eq!(target_state(&rebuilt), (1, initially_tapped));
            assert_labels(&rebuilt, controller, "Tap", "Do not tap");
            reject_forged_choice(&rebuilt, controller);
            let first_pending = rebuilt.pending_value_decision().unwrap();
            let first_command = MagicCommand::ChooseValue {
                decision_id: first_pending.id,
                decision_revision: first_pending.expected_revision,
                value: DecisionValue::Bool(first),
            };
            // Scalar choice IDs can be reused within a held command. Capture
            // the host fence and the encoded issued action at this prompt;
            // rebinding a raw Boolean after advancing would test a new answer.
            let first_fence = rebuilt.player_view_fence();
            let first_command_id = rebuilt.pending_command_id().unwrap();
            let mut first_projection = ViewerProjection::for_player_view(controller, 7);
            let first_action = rebuilt
                .player_view_action_for_command(&mut first_projection, controller, &first_command)
                .expect("first-stage issued action");
            let first_action = vizier_magic_wire::decode_recipient_action(
                &vizier_magic_wire::encode_recipient_action(&first_action),
            )
            .unwrap();
            let result = answer(&mut rebuilt, controller, first);
            if let Some(second) = second {
                assert!(matches!(
                    result,
                    MagicOutcome::SuspendedValueChoice(_) | MagicOutcome::Committed(_)
                ));
                assert_eq!(
                    target_state(&rebuilt),
                    (1, initially_tapped),
                    "no counter replay before second choice"
                );
                for viewer in [A, B] {
                    view_roundtrip_and_root(&rebuilt, viewer, "anatomist", "second Boolean");
                }
                let before = rebuilt.state().clone();
                assert!(
                    rebuilt
                        .player_view_action_for_command(
                            &mut ViewerProjection::for_player_view(controller, 7),
                            controller,
                            &first_command,
                        )
                        .is_err(),
                    "first-stage answer cannot bind to the second question"
                );
                let stale = rebuilt.clone();
                assert!(stale.player_view_fence() != first_fence);
                assert!(
                    stale
                        .player_view_dispatch_at(
                            &first_fence,
                            &mut first_projection,
                            &first_action,
                            ActorId(100 + u64::from(controller.0)),
                            first_command_id,
                        )
                        .is_err(),
                    "first-stage issued answer cannot be substituted for the second"
                );
                assert_eq!(stale.state(), &before);
                assert_eq!(rebuilt.state(), &before);
                let mut again = root(&rebuilt, controller).expect("second serialized root");
                assert_labels(&again, controller, "Untap", "Leave unchanged");
                reject_forged_choice(&again, controller);
                assert!(matches!(
                    answer(&mut again, controller, second),
                    MagicOutcome::Committed(_)
                ));
                rebuilt = again;
            } else {
                assert!(matches!(result, MagicOutcome::Committed(_)));
            }
            assert_eq!(
                target_state(&rebuilt),
                (1, final_tapped),
                "one counter and requested tap state"
            );
        }
    }
}

#[test]
fn printed_anatomist_illegal_target_at_resolution_does_not_offer_a_choice() {
    let (native, _) = on_stack(A, false);
    for viewer in [A, B] {
        let mut game = root(&native, viewer).expect("stack root before response");
        let mut id = 8000;
        assert!(matches!(
            pass(&mut game, &mut id),
            MagicOutcome::Committed(_)
        ));
        tap_mana(&mut game, &mut id, B, ISLAND, 1);
        let spell = object_in(&game, Some(B), ZoneKind::Hand, UNSUMMON);
        let target = object_in(&game, None, ZoneKind::Battlefield, BEAR);
        let MagicOutcome::Suspended(choice) = submit(
            &mut game,
            &mut id,
            B,
            MagicCommand::CastSpell { object: spell },
        ) else {
            panic!("Unsummon target")
        };
        let outcome = submit(
            &mut game,
            &mut id,
            B,
            choice.choose_single(Target::Object(target)).unwrap(),
        );
        finish_payment(&mut game, &mut id, outcome);
        crate::knight::resolve(&mut game, &mut id);
        assert!(game.pending_value_decision().is_none());
        crate::knight::resolve(&mut game, &mut id);
        assert!(
            game.pending_value_decision().is_none(),
            "illegal target fizzles whole ability"
        );
        let _bear = object_in(&game, Some(B), ZoneKind::Hand, BEAR);
        let flow = game.state().active_flow_context().unwrap();
        assert!(
            flow.objects_in(flow.location(ZoneKind::Stack, None).unwrap())
                .unwrap()
                .is_empty()
        );
    }
}

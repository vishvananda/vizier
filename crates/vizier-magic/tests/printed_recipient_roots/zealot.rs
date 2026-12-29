//! Zealot's unblocked trigger and the resulting prevention at recipient roots.
#[path = "zealot_control.rs"]
mod control;

use crate::common::{pass, submit, view_roundtrip_and_root, wire_pack};
use crate::knight::{object_in, root};
use vizier_core::{ActorId, ClientCommandId, MatchId, PlayerId};
use vizier_magic_wire::state::{ObjectRole, PhaseKind, PriorityState, StepKind, ZoneKind};
use vizier_magic_wire::{
    AnalysisHandle, CommandRejection, MagicCommand, MagicEngine, MagicOutcome, PuzzleCard,
    PuzzleSetup, SimulationAction, SimulationActionKind, SimulationError, SimulationTarget, Target,
    TargetSelection, ViewerProjection,
};

const A: PlayerId = PlayerId(1);
const B: PlayerId = PlayerId(2);
const ZEALOT: &str = "4107d0e3-608b-4024-b433-40c5d8b63549";
const GIANT: &str = "342199e0-15b6-4824-83da-25caef2592b3";
const SHOCK: &str = "a9d288b8-cdc1-4e55-a0c9-d6edfc95e65d";
const MOUNTAIN: &str = "a3fb7228-e76b-4e96-a40e-20b5fed75685";
const ISLAND: &str = "b2c6aa39-2d2a-459c-a555-fb48ba993373";

fn game() -> MagicEngine {
    let raw = include_str!("zealot-source.json");
    let printed: vizier_content_magic_compiler::CardSource =
        serde_json::from_str(raw).expect("normalized Zealot source");
    assert_eq!(printed.oracle_id, ZEALOT);
    let source = format!(
        "{}\n{}",
        serde_json::to_string(&printed).unwrap(),
        include_str!("sporeweb-sources.jsonl")
    );
    let pack = wire_pack(&source);
    let mut rows = vec![
        (ZEALOT, A, ZoneKind::Battlefield),
        (GIANT, B, ZoneKind::Battlefield),
        (SHOCK, A, ZoneKind::Hand),
        (MOUNTAIN, A, ZoneKind::Battlefield),
    ];
    for player in [A, B] {
        rows.extend(std::iter::repeat_n((ISLAND, player, ZoneKind::Library), 8));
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
    MagicEngine::new_puzzle(
        MatchId([218; 16]),
        [218; 32],
        pack,
        &PuzzleSetup {
            life: [20, 20],
            cards,
        },
    )
    .unwrap()
}

fn advance(game: &mut MagicEngine, id: &mut u64, ready: impl Fn(&MagicEngine) -> bool) {
    for _ in 0..100 {
        if ready(game) {
            return;
        }
        let flow = game.state().active_flow_context().unwrap();
        let active = flow.flow().turn.player.active().unwrap();
        let outcome = if flow.flow().priority == PriorityState::Unavailable
            && flow.flow().turn.step == Some(StepKind::DeclareAttackers)
        {
            submit(
                game,
                id,
                active,
                MagicCommand::DeclareAttackers {
                    attackers: vec![],
                    defender: if active == A { B } else { A },
                    bands: vec![],
                    attacker_defenders: vec![],
                },
            )
        } else {
            pass(game, id)
        };
        assert!(
            matches!(outcome, MagicOutcome::Committed(_)),
            "advance: {outcome:?}"
        );
    }
    panic!("requested boundary not reached");
}

fn unblocked_target(game: &mut MagicEngine, id: &mut u64) {
    advance(game, id, |g| {
        let f = g.state().active_flow_context().unwrap();
        f.flow().turn.player.active() == Some(A)
            && f.flow().turn.step == Some(StepKind::DeclareAttackers)
            && f.flow().priority == PriorityState::Unavailable
    });
    let attacker = object_in(game, None, ZoneKind::Battlefield, ZEALOT);
    assert!(matches!(
        submit(
            game,
            id,
            A,
            MagicCommand::DeclareAttackers {
                attackers: vec![attacker],
                defender: B,
                bands: vec![],
                attacker_defenders: vec![],
            }
        ),
        MagicOutcome::Committed(_)
    ));
    advance(game, id, |g| {
        let flow = g.state().active_flow_context().unwrap();
        flow.flow().turn.step == Some(StepKind::DeclareBlockers)
            && flow.flow().priority == PriorityState::Unavailable
    });
    let outcome = submit(
        game,
        id,
        B,
        MagicCommand::DeclareBlockers { blocks: vec![] },
    );
    assert!(
        matches!(
            outcome,
            MagicOutcome::Committed(_) | MagicOutcome::Suspended(_)
        ),
        "block: {outcome:?}"
    );
    for _ in 0..8 {
        if game.pending_target_decision().is_some() {
            return;
        }
        let outcome = pass(game, id);
        assert!(
            matches!(
                outcome,
                MagicOutcome::Committed(_) | MagicOutcome::Suspended(_)
            ),
            "target: {outcome:?}"
        );
    }
    panic!("unblocked target was not announced");
}

fn choose_target(game: &mut MagicEngine, id: &mut u64) {
    let decision = game.pending_target_decision().unwrap();
    assert_eq!(decision.authority, A);
    let giant = object_in(game, None, ZoneKind::Battlefield, GIANT);
    let command = decision
        .choose_single(Target::Object(giant))
        .expect("creature target");
    let mut projection = ViewerProjection::for_player_view(A, 7);
    let action = game
        .player_view_action_for_command(&mut projection, A, &command)
        .expect("issued target action");
    let action = vizier_magic_wire::decode_recipient_action(
        &vizier_magic_wire::encode_recipient_action(&action),
    )
    .unwrap();
    let forged = SimulationAction {
        player: A,
        kind: SimulationActionKind::ChooseTarget(SimulationTarget::Card(AnalysisHandle(u64::MAX))),
    };
    assert!(
        game.player_view_dispatch(
            &mut projection,
            &forged,
            ActorId(101),
            ClientCommandId(9999)
        )
        .is_err(),
        "unknown target handle"
    );
    let pending = game.pending_command_id().unwrap();
    let (meta, bound) = game
        .player_view_dispatch(&mut projection, &action, ActorId(101), pending)
        .expect("bind issued target");
    assert!(matches!(
        game.submit(meta, bound),
        MagicOutcome::Committed(_)
    ));
    assert!(
        game.player_view_dispatch(
            &mut projection,
            &action,
            ActorId(101),
            ClientCommandId(9999)
        )
        .is_err(),
        "stale target action"
    );
    *id = pending.0 + 1;
}

fn resolve_offer(game: &mut MagicEngine, id: &mut u64, answer: bool) {
    for _ in 0..8 {
        if game.pending_object_choice_decision().is_some() {
            break;
        }
        let outcome = pass(game, id);
        assert!(
            matches!(
                outcome,
                MagicOutcome::Committed(_) | MagicOutcome::SuspendedObjectChoice(_)
            ),
            "offer: {outcome:?}"
        );
    }
    let mut continued = None;
    for viewer in [A, B] {
        // This public optional-resolution wait retains its continuation even
        // for B, unlike the private target announcement above.
        let mut branch = crate::knight::root_with_graph(game, viewer, |graph| {
            assert!(graph.pending);
            let control = graph.decision_control.expect("optional decision control");
            assert_eq!((control.subject, control.authority), (A, A));
            assert!(graph.pending_object_choice.is_some());
            assert!(graph.pending_targets.is_none());
        })
        .expect("public optional damage recipient root");
        assert_eq!(branch.semantic_actor(), A);
        let choice = branch
            .pending_object_choice_decision()
            .expect("optional damage choice");
        assert_eq!(choice.authority, A);
        assert_eq!(choice.player, A);
        assert_eq!(choice.candidates, vec![choice.source]);
        // Acceptance selects the offered stack object; cancellation declines.
        let command = if answer {
            choice.choose(choice.source).expect("offered trigger")
        } else {
            choice.cancel()
        };
        let before = branch.state().clone();
        let pending = branch.pending_command_id().unwrap();
        assert!(
            branch
                .player_view_action_for_command(
                    &mut ViewerProjection::for_player_view(B, 7),
                    B,
                    &command
                )
                .is_err(),
            "opponent cannot answer the offer"
        );
        // A fresh recipient root's receipt belongs to its reconstructed
        // command actor (1 or 2), not the fixture's ActorId(102).
        let mut wrong_id = pending.0;
        assert!(matches!(
            submit(&mut branch, &mut wrong_id, B, command.clone()),
            MagicOutcome::Rejected(CommandRejection::NoPendingCommand)
        ));
        assert_eq!(branch.state(), &before);
        assert_eq!(branch.pending_command_id(), Some(pending));
        assert_eq!(branch.pending_object_choice_decision(), Some(choice));

        let mut projection = ViewerProjection::for_player_view(A, 7);
        let action = branch
            .player_view_action_for_command(&mut projection, A, &command)
            .expect("issued optional action");
        let action = vizier_magic_wire::decode_recipient_action(
            &vizier_magic_wire::encode_recipient_action(&action),
        )
        .unwrap();
        assert!(
            branch
                .player_view_dispatch(
                    &mut ViewerProjection::for_player_view(B, 7),
                    &action,
                    ActorId(102),
                    pending
                )
                .is_err(),
            "opponent cannot dispatch the offer"
        );
        let mut wrong_action = action.clone();
        wrong_action.player = B;
        assert!(matches!(
            branch.player_view_dispatch(
                &mut ViewerProjection::for_player_view(B, 7),
                &wrong_action,
                ActorId(102),
                pending
            ),
            Err(SimulationError::InvalidAction)
        ));
        assert_eq!(branch.state(), &before);
        assert_eq!(branch.pending_command_id(), Some(pending));
        let (meta, bound) = branch
            .player_view_dispatch(
                &mut projection,
                &action,
                ActorId(101),
                ClientCommandId(9999),
            )
            .expect("bind issued optional action");
        assert_eq!(meta.command_id, pending);
        assert_eq!(meta.player, A);
        assert!(matches!(
            branch.submit(meta, bound),
            MagicOutcome::Committed(_)
        ));
        assert!(
            branch
                .player_view_dispatch(
                    &mut projection,
                    &action,
                    ActorId(101),
                    ClientCommandId(9999)
                )
                .is_err(),
            "stale optional action"
        );
        assert_eq!(giant_damage(&branch), if answer { 1 } else { 0 });
        if viewer == A {
            *id = pending.0 + 1;
            continued = Some(branch);
        } else {
            control::assert_attacker_tapped(&branch);
            control::noncombat_and_combat(&branch, answer);
            let mut branch_id = pending.0 + 1;
            advance(&mut branch, &mut branch_id, |g| {
                g.state().active_flow_context().unwrap().flow().turn.phase
                    == PhaseKind::PostcombatMain
            });
            assert_eq!(
                branch.state().root_instance().players[&B].life.get(),
                if answer { 20 } else { 19 }
            );
        }
    }
    *game = continued.expect("chooser continuation");
}

fn giant_damage(game: &MagicEngine) -> i64 {
    let giant = object_in(game, None, ZoneKind::Battlefield, GIANT);
    let flow = game.state().active_flow_context().unwrap();
    let object = flow.objects().find(|(id, _)| *id == giant).unwrap().1;
    let ObjectRole::Permanent(permanent) = &object.role else {
        panic!("giant permanent")
    };
    permanent.damage.marked.get()
}

#[test]
fn printed_zealot_target_cannot_be_announced_before_blockers() {
    let mut game = game();
    let mut id = 1;
    advance(&mut game, &mut id, |g| {
        let flow = g.state().active_flow_context().unwrap();
        flow.flow().turn.player.active() == Some(A)
            && flow.flow().turn.step == Some(StepKind::DeclareAttackers)
            && flow.flow().priority == PriorityState::Unavailable
    });
    let attacker = object_in(&game, None, ZoneKind::Battlefield, ZEALOT);
    assert!(matches!(
        submit(
            &mut game,
            &mut id,
            A,
            MagicCommand::DeclareAttackers {
                attackers: vec![attacker],
                defender: B,
                bands: vec![],
                attacker_defenders: vec![],
            }
        ),
        MagicOutcome::Committed(_)
    ));
    // The attacker declaration is a recorded command on this branch.
    let mut early_command_id = id - 1;
    let early = game.clone();
    assert!(early.pending_target_decision().is_none());

    advance(&mut game, &mut id, |g| {
        let flow = g.state().active_flow_context().unwrap();
        flow.flow().turn.step == Some(StepKind::DeclareBlockers)
            && flow.flow().priority == PriorityState::Unavailable
    });
    assert!(matches!(
        submit(
            &mut game,
            &mut id,
            B,
            MagicCommand::DeclareBlockers { blocks: vec![] }
        ),
        MagicOutcome::Committed(_) | MagicOutcome::Suspended(_)
    ));
    for _ in 0..8 {
        if game.pending_target_decision().is_some() {
            break;
        }
        assert!(matches!(
            pass(&mut game, &mut id),
            MagicOutcome::Committed(_) | MagicOutcome::Suspended(_)
        ));
    }
    let decision = game
        .pending_target_decision()
        .expect("unblocked trigger target");
    let giant = object_in(&game, None, ZoneKind::Battlefield, GIANT);
    let command = decision.choose_single(Target::Object(giant)).unwrap();
    let mut later_projection = ViewerProjection::for_player_view(A, 7);
    let later_action = game
        .player_view_action_for_command(&mut later_projection, A, &command)
        .expect("target action issued after blockers");
    let later_action = vizier_magic_wire::decode_recipient_action(
        &vizier_magic_wire::encode_recipient_action(&later_action),
    )
    .unwrap();

    let mut native_early = early.clone();
    let before = native_early.state().clone();
    assert!(matches!(
        submit(&mut native_early, &mut early_command_id, A, command.clone()),
        MagicOutcome::Rejected(CommandRejection::NoPendingDecision)
    ));
    assert_eq!(native_early.state(), &before);
    for viewer in [A, B] {
        view_roundtrip_and_root(&early, viewer, "Zealot", "before blockers");
        let recipient = root(&early, viewer).expect("early recipient root");
        assert!(recipient.pending_target_decision().is_none());
        let before = recipient.state().clone();
        assert!(
            recipient
                .player_view_dispatch(
                    &mut ViewerProjection::for_player_view(viewer, 7),
                    &later_action,
                    ActorId(100 + u64::from(viewer.0)),
                    ClientCommandId(9999),
                )
                .is_err()
        );
        assert_eq!(recipient.state(), &before);
    }
    choose_target(&mut game, &mut id);
}

#[test]
fn printed_zealot_choice_and_combat_across_recipient_roots() {
    let initial = game();
    let mut id = 1;
    for viewer in [A, B] {
        view_roundtrip_and_root(&initial, viewer, "Zealot", "initial");
    }
    for initial_viewer in [A, B] {
        let mut initial = crate::knight::root_with_graph(&initial, initial_viewer, |graph| {
            assert!(
                graph.visible_other_hands.is_empty(),
                "opponent hand stays private"
            );
        })
        .expect("initial recipient root");
        unblocked_target(&mut initial, &mut id);
        control::assert_attacker_tapped(&initial);
        for viewer in [A, B] {
            view_roundtrip_and_root(&initial, viewer, "Zealot", "unblocked target");
        }
        let observer = crate::knight::root_with_graph(&initial, B, |graph| {
            assert!(graph.pending);
            let control = graph.decision_control.expect("target decision control");
            assert_eq!((control.subject, control.authority), (A, A));
            assert!(graph.pending_targets.is_none());
            assert!(graph.is_private_wait_for(B));
        });
        assert!(matches!(
            observer,
            Err(SimulationError::IncompleteKnowledge)
        ));
        let mut forged = root(&initial, A).expect("target authority root");
        let target = forged.pending_target_decision().unwrap();
        assert_eq!((target.player, target.authority), (A, A));
        assert_eq!(forged.semantic_actor(), A);
        let mut command_id = forged.pending_command_id().unwrap().0;
        let before = forged.state().clone();
        let giant = object_in(&forged, None, ZoneKind::Battlefield, GIANT);
        let legal = target.choose_single(Target::Object(giant)).unwrap();
        assert!(matches!(
            forged.player_view_action_for_command(
                &mut ViewerProjection::for_player_view(B, 7),
                B,
                &legal
            ),
            Err(SimulationError::InvalidAction)
        ));
        let mut projection = ViewerProjection::for_player_view(A, 7);
        let mut wrong_action = forged
            .player_view_action_for_command(&mut projection, A, &legal)
            .expect("issued target action");
        wrong_action.player = B;
        assert!(matches!(
            forged.player_view_dispatch(
                &mut ViewerProjection::for_player_view(B, 7),
                &wrong_action,
                ActorId(102),
                ClientCommandId(command_id)
            ),
            Err(SimulationError::InvalidAction)
        ));
        let mut wrong_id = command_id;
        assert!(matches!(
            submit(&mut forged, &mut wrong_id, B, legal),
            MagicOutcome::Rejected(CommandRejection::NoPendingCommand)
        ));
        assert_eq!(forged.state(), &before);
        assert_eq!(
            forged.pending_command_id(),
            Some(ClientCommandId(command_id))
        );
        assert_eq!(forged.pending_target_decision(), Some(target.clone()));
        let invalid = MagicCommand::ChooseTargets {
            decision_id: target.id,
            decision_revision: target.expected_revision,
            groups: vec![TargetSelection {
                group_id: target.groups[0].id,
                targets: vec![Target::Player(B)],
                divisions: vec![],
            }],
        };
        assert!(matches!(
            submit(&mut forged, &mut command_id, A, invalid),
            MagicOutcome::Rejected(CommandRejection::IllegalTargetDecision)
        ));
        assert_eq!(forged.state(), &before);
        for accepted in [true, false] {
            let mut game = root(&initial, A).expect("target root");
            choose_target(&mut game, &mut id);
            resolve_offer(&mut game, &mut id, accepted);
            assert_eq!(giant_damage(&game), if accepted { 1 } else { 0 });
            for viewer in [A, B] {
                let mut branch = root(&game, viewer).expect("post-resolution root");
                control::assert_attacker_tapped(&branch);
                // The independent Shock control needs A's pre-damage priority
                // and the untapped Mountain it explicitly uses for payment.
                let mountain = object_in(&branch, None, ZoneKind::Battlefield, MOUNTAIN);
                let flow = branch.state().active_flow_context().unwrap();
                assert_eq!(flow.flow().turn.step, Some(StepKind::DeclareBlockers));
                assert!(matches!(
                    flow.flow().priority,
                    PriorityState::Window { holder, .. } if holder == A
                ));
                let ObjectRole::Permanent(land) = &flow
                    .objects()
                    .find(|(id, _)| *id == mountain)
                    .unwrap()
                    .1
                    .role
                else {
                    panic!("Mountain permanent")
                };
                assert_eq!(land.base_controller, A);
                assert!(!land.tapped, "Shock mana source is available");
                control::noncombat_and_combat(&branch, accepted);
                let mut id = 6000 + u64::from(viewer.0) * 100;
                advance(&mut branch, &mut id, |g| {
                    g.state().active_flow_context().unwrap().flow().turn.phase
                        == PhaseKind::PostcombatMain
                });
                assert_eq!(
                    branch.state().root_instance().players[&B].life.get(),
                    if accepted { 20 } else { 19 }
                );
                if accepted {
                    let turn = branch
                        .state()
                        .active_flow_context()
                        .unwrap()
                        .flow()
                        .turn
                        .turn;
                    advance(&mut branch, &mut id, |g| {
                        let t = &g.state().active_flow_context().unwrap().flow().turn;
                        t.turn > turn
                            && t.player.active() == Some(A)
                            && t.phase == PhaseKind::PrecombatMain
                    });
                    unblocked_target(&mut branch, &mut id);
                    choose_target(&mut branch, &mut id);
                    resolve_offer(&mut branch, &mut id, false);
                    advance(&mut branch, &mut id, |g| {
                        g.state().active_flow_context().unwrap().flow().turn.phase
                            == PhaseKind::PostcombatMain
                    });
                    assert_eq!(
                        branch.state().root_instance().players[&B].life.get(),
                        19,
                        "prevention expires at cleanup"
                    );
                }
            }
        }
    }
}

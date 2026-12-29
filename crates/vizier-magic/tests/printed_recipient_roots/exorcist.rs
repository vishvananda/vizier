//! Selfless Exorcist's printed graveyard target through serialized recipient roots.
use crate::common::{finish_payment, pass, submit, view_roundtrip_and_root, wire_pack};
use crate::knight::{object_in, resolve, root};
use vizier_core::{ActorId, ClientCommandId, MatchId, PlayerId};
use vizier_magic_wire::state::{ObjectRole, PhaseKind, ZoneKind};
use vizier_magic_wire::{
    AbilityActivation, MagicCommand, MagicEngine, MagicOutcome, PuzzleCard, PuzzleSetup, Target,
    TargetSelection, ViewerProjection,
};

const A: PlayerId = PlayerId(1);
const B: PlayerId = PlayerId(2);
const EXORCIST: &str = "78e875b1-e621-4bf0-ad81-24ed9e2b43f8";
const BEAR: &str = "14c8f55d-d177-4c25-a931-ebeb9e6062a0";
const PLAINS: &str = "bc71ebf6-2056-41f7-be35-b2e5c34afa99";
const YORION: &str = "e15504a7-2b67-4185-b916-172145f10b19";

fn setup(owner: PlayerId, target: &str) -> (MagicEngine, u64) {
    let pack = wire_pack(include_str!("exorcist-sources.jsonl"));
    let mut rows = vec![
        (EXORCIST, A, ZoneKind::Battlefield),
        (target, owner, ZoneKind::Graveyard),
        (PLAINS, B, ZoneKind::Graveyard),
        (BEAR, B, ZoneKind::Battlefield),
        (PLAINS, A, ZoneKind::Hand),
        (PLAINS, B, ZoneKind::Hand),
    ];
    for player in [A, B] {
        rows.extend(std::iter::repeat_n((PLAINS, player, ZoneKind::Library), 4));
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
        MatchId([191; 16]),
        [191; 32],
        pack,
        &PuzzleSetup {
            life: [20, 20],
            cards,
        },
    )
    .unwrap();
    let mut id = 1;
    while {
        let turn = &game.state().active_flow_context().unwrap().flow().turn;
        turn.phase != PhaseKind::PrecombatMain || turn.step.is_some()
    } {
        assert!(matches!(
            pass(&mut game, &mut id),
            MagicOutcome::Committed(_)
        ));
    }
    (game, id)
}

fn permanent_state(game: &MagicEngine) -> (bool, i64) {
    let source = object_in(game, None, ZoneKind::Battlefield, EXORCIST);
    let flow = game.state().active_flow_context().unwrap();
    let state = flow.objects().find(|(id, _)| *id == source).unwrap().1;
    let ObjectRole::Permanent(permanent) = &state.role else {
        panic!("source permanent")
    };
    (permanent.tapped, permanent.damage.marked.get())
}

fn visible_hand(game: &MagicEngine, viewer: PlayerId, owner: PlayerId) -> usize {
    game.project(viewer)
        .zones
        .iter()
        .find(|zone| zone.kind == ZoneKind::Hand && zone.owner == Some(owner))
        .unwrap()
        .cards
        .len()
}

#[test]
fn printed_exorcist_recipient_targets_tap_and_damage() {
    for (owner, target_name, damage, lethal) in [
        (A, BEAR, 2, false),
        (B, BEAR, 2, false),
        (B, YORION, 4, true),
    ] {
        let (game, _) = setup(owner, target_name);
        assert_eq!(visible_hand(&game, A, B), 0);
        assert_eq!(visible_hand(&game, B, A), 0);
        for viewer in [A, B] {
            view_roundtrip_and_root(&game, viewer, "exorcist", "initial");
            root(&game, viewer).expect("independent initial recipient root");
        }
        for initial_recipient in [A, B] {
            let mut game = root(&game, initial_recipient).expect("independent initial root");
            let source = object_in(&game, None, ZoneKind::Battlefield, EXORCIST);
            let command = MagicCommand::ActivateAbility {
                activation: AbilityActivation {
                    source,
                    ability_ordinal: 0,
                },
            };
            let mut projection = ViewerProjection::for_player_view(A, 7);
            let fence = game.player_view_fence();
            let action = game
                .player_view_action_for_command(&mut projection, A, &command)
                .expect("issued activation");
            let action = vizier_magic_wire::decode_recipient_action(
                &vizier_magic_wire::encode_recipient_action(&action),
            )
            .unwrap();
            let before = game.state().clone();
            assert!(
                game.player_view_dispatch_at(
                    &fence,
                    &mut ViewerProjection::for_player_view(B, 7),
                    &action,
                    ActorId(102),
                    ClientCommandId(8100)
                )
                .is_err()
            );
            assert_eq!(game.state(), &before);
            let (meta, bound) = game
                .player_view_dispatch_at(
                    &fence,
                    &mut projection,
                    &action,
                    ActorId(101),
                    ClientCommandId(8101),
                )
                .expect("authorized activation");
            assert_eq!(bound, command);
            let MagicOutcome::Suspended(_) = game.submit(meta, bound) else {
                panic!("target choice")
            };
            for viewer in [A, B] {
                view_roundtrip_and_root(&game, viewer, "exorcist", "target choice");
            }
            let mut game = root(&game, A).expect("chooser's serialized root");
            let choice = game.pending_target_decision().unwrap();
            let chosen = object_in(&game, Some(owner), ZoneKind::Graveyard, target_name);
            let land = object_in(&game, Some(B), ZoneKind::Graveyard, PLAINS);
            let live = object_in(&game, None, ZoneKind::Battlefield, BEAR);
            assert!(choice.choose_single(Target::Object(land)).is_none());
            assert!(choice.choose_single(Target::Object(live)).is_none());
            let before = game.state().clone();
            for invalid in [land, live] {
                let forged = MagicCommand::ChooseTargets {
                    decision_id: choice.id,
                    decision_revision: choice.expected_revision,
                    groups: vec![TargetSelection {
                        group_id: choice.groups[0].id,
                        targets: vec![Target::Object(invalid)],
                        divisions: Vec::new(),
                    }],
                };
                let mut projection = ViewerProjection::for_player_view(A, 7);
                let fence = game.player_view_fence();
                let action = game
                    .player_view_action_for_command(&mut projection, A, &forged)
                    .expect("bind the proposed continuation");
                let action = vizier_magic_wire::decode_recipient_action(
                    &vizier_magic_wire::encode_recipient_action(&action),
                )
                .unwrap();
                assert_eq!(game.state(), &before);
                let command_id = game.pending_command_id().unwrap();
                let (meta, bound) = game
                    .player_view_dispatch_at(
                        &fence,
                        &mut projection,
                        &action,
                        ActorId(101),
                        command_id,
                    )
                    .expect("dispatch the proposed continuation");
                assert_eq!(bound, forged);
                assert_eq!(game.state(), &before);
                assert!(
                    matches!(game.submit(meta, bound), MagicOutcome::Rejected(_)),
                    "an ineligible target must be rejected"
                );
                assert_eq!(game.state(), &before);
            }
            let command = choice
                .choose_single(Target::Object(chosen))
                .expect("graveyard creature target");
            let mut projection = ViewerProjection::for_player_view(A, 7);
            let issued = game.player_view_fence();
            let action = game
                .player_view_action_for_command(&mut projection, A, &command)
                .expect("issued target capability");
            let action = vizier_magic_wire::decode_recipient_action(
                &vizier_magic_wire::encode_recipient_action(&action),
            )
            .unwrap();
            assert!(
                game.player_view_dispatch_at(
                    &issued,
                    &mut ViewerProjection::for_player_view(B, 7),
                    &action,
                    ActorId(102),
                    ClientCommandId(8102)
                )
                .is_err()
            );
            assert_eq!(game.state(), &before);
            let command_id = game.pending_command_id().unwrap();
            let (meta, bound) = game
                .player_view_dispatch_at(
                    &issued,
                    &mut projection,
                    &action,
                    ActorId(101),
                    command_id,
                )
                .expect("target continuation dispatch");
            assert_eq!(bound, command);
            let outcome = game.submit(meta, bound);
            let mut id = command_id.0;
            finish_payment(&mut game, &mut id, outcome);
            assert_eq!(permanent_state(&game), (true, 0));
            let after = game.state().clone();
            assert!(
                game.player_view_dispatch_at(
                    &issued,
                    &mut projection,
                    &action,
                    ActorId(101),
                    ClientCommandId(8103)
                )
                .is_err(),
                "issued target expired"
            );
            assert_eq!(game.state(), &after);
            for viewer in [A, B] {
                view_roundtrip_and_root(&game, viewer, "exorcist", "paid ability on stack");
                let mut branch = root(&game, viewer).expect("independent stack root");
                let mut branch_id = 9000 + 100 * u64::from(viewer.0);
                let recipient = object_in(&branch, None, ZoneKind::Battlefield, EXORCIST);
                let previous_batches = branch.batches().len();
                resolve(&mut branch, &mut branch_id);
                let exiled = object_in(&branch, None, ZoneKind::Exile, target_name);
                let dealt = branch.batches()[previous_batches..]
                    .iter()
                    .flat_map(|batch| &batch.events)
                    .filter_map(|event| match &event.kind {
                        vizier_magic_wire::state::MagicEventKind::DamageDealt(event) => Some(event),
                        _ => None,
                    })
                    .flat_map(|event| &event.assignments)
                    .collect::<Vec<_>>();
                assert_eq!(dealt.len(), 1, "one damage source");
                assert_eq!(
                    dealt[0].source,
                    vizier_magic_wire::state::ObjectReference::Live(exiled),
                    "the exiled card, not the Exorcist, is the damage source"
                );
                assert!(dealt[0].recipients.iter().any(|entry| matches!(entry,
                    vizier_magic_wire::state::DamageRecipient::Object { object, amount }
                        if *object == recipient && amount.get() == damage)));
                if lethal {
                    object_in(&branch, Some(A), ZoneKind::Graveyard, EXORCIST);
                } else {
                    assert_eq!(permanent_state(&branch), (true, damage));
                }
                assert_eq!(visible_hand(&branch, A, B), 0);
                assert_eq!(visible_hand(&branch, B, A), 0);
                for observer in [A, B] {
                    view_roundtrip_and_root(&branch, observer, "exorcist", "resolved");
                }
            }
        }
    }
}

const ISLAND: &str = "b2c6aa39-2d2a-459c-a555-fb48ba993373";
const UNSUMMON: &str = "837182db-1bf3-4a2c-bd01-1af9d9873561";

fn response_setup() -> (MagicEngine, u64) {
    let pack = wire_pack(include_str!("exorcist-sources.jsonl"));
    let mut rows = vec![
        (EXORCIST, A, ZoneKind::Battlefield),
        (EXORCIST, B, ZoneKind::Battlefield),
        (BEAR, B, ZoneKind::Graveyard),
        (UNSUMMON, B, ZoneKind::Hand),
        (ISLAND, B, ZoneKind::Battlefield),
        (PLAINS, A, ZoneKind::Hand),
    ];
    for player in [A, B] {
        rows.extend(std::iter::repeat_n((PLAINS, player, ZoneKind::Library), 4));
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
        MatchId([192; 16]),
        [192; 32],
        pack,
        &PuzzleSetup {
            life: [20, 20],
            cards,
        },
    )
    .unwrap();
    let mut id = 1;
    while {
        let turn = &game.state().active_flow_context().unwrap().flow().turn;
        turn.phase != PhaseKind::PrecombatMain || turn.step.is_some()
    } {
        assert!(matches!(
            pass(&mut game, &mut id),
            MagicOutcome::Committed(_)
        ));
    }
    (game, id)
}

fn exorcist_controlled(game: &MagicEngine, controller: PlayerId) -> vizier_core::ObjectId {
    let definition = game.card_pack().id_for_oracle(EXORCIST).unwrap();
    let flow = game.state().active_flow_context().unwrap();
    flow.objects_in(flow.location(ZoneKind::Battlefield, None).unwrap()).unwrap()
        .iter().copied().find(|object| flow.objects().any(|(id, state)| {
            id == *object && state.representation.card_like()
                .and_then(vizier_magic_wire::state::CardLikeRepresentation::card_definition) == Some(definition)
                && matches!(&state.role, ObjectRole::Permanent(permanent) if permanent.base_controller == controller)
        })).expect("controller's Exorcist")
}

fn activate_target(game: &mut MagicEngine, id: &mut u64, player: PlayerId) {
    let source = exorcist_controlled(game, player);
    let target = object_in(game, Some(B), ZoneKind::Graveyard, BEAR);
    let MagicOutcome::Suspended(choice) = submit(
        game,
        id,
        player,
        MagicCommand::ActivateAbility {
            activation: AbilityActivation {
                source,
                ability_ordinal: 0,
            },
        },
    ) else {
        panic!("graveyard target decision")
    };
    let outcome = submit(
        game,
        id,
        player,
        choice.choose_single(Target::Object(target)).unwrap(),
    );
    finish_payment(game, id, outcome);
}

#[test]
fn printed_exorcist_response_invalidation_and_vanished_source() {
    for remove_source in [false, true] {
        let (mut native, mut id) = response_setup();
        activate_target(&mut native, &mut id, A);
        for viewer in [A, B] {
            view_roundtrip_and_root(&native, viewer, "exorcist", "before response");
            let mut game = root(&native, viewer).expect("response root");
            let mut id = 10000 + 100 * u64::from(viewer.0);
            assert!(matches!(
                pass(&mut game, &mut id),
                MagicOutcome::Committed(_)
            ));
            if remove_source {
                crate::knight::tap_mana(&mut game, &mut id, B, ISLAND, 1);
                let source = exorcist_controlled(&game, A);
                crate::knight::cast_target(&mut game, &mut id, B, UNSUMMON, source);
            } else {
                activate_target(&mut game, &mut id, B);
            }
            for observer in [A, B] {
                view_roundtrip_and_root(&game, observer, "exorcist", "response on stack");
            }
            resolve(&mut game, &mut id);
            if remove_source {
                object_in(&game, Some(A), ZoneKind::Hand, EXORCIST);
                object_in(&game, Some(B), ZoneKind::Graveyard, BEAR);
            } else {
                object_in(&game, None, ZoneKind::Exile, BEAR);
            }
            resolve(&mut game, &mut id);
            object_in(&game, None, ZoneKind::Exile, BEAR);
            if remove_source {
                object_in(&game, Some(A), ZoneKind::Hand, EXORCIST);
            } else {
                let source = exorcist_controlled(&game, A);
                let flow = game.state().active_flow_context().unwrap();
                let state = flow.objects().find(|(id, _)| *id == source).unwrap().1;
                let ObjectRole::Permanent(permanent) = &state.role else {
                    panic!("source")
                };
                assert!(permanent.tapped);
                assert_eq!(
                    permanent.damage.marked.get(),
                    0,
                    "illegal target counters the ability"
                );
            }
            for observer in [A, B] {
                view_roundtrip_and_root(&game, observer, "exorcist", "response resolved");
            }
        }
    }
}

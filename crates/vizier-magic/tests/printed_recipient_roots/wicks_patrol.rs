//! Wick's Patrol's printed mill and reflexive target through serialized recipient roots.
#![forbid(clippy::wildcard_enum_match_arm)]
use crate::common::{finish_payment, pass, region, submit, view_roundtrip_and_root, wire_pack};
use crate::knight::{object_in, resolve, root, tap_mana};
use vizier_core::{ActorId, ClientCommandId, MatchId, ObjectId, PlayerId};
use vizier_magic_wire::state::{ObjectRole, PhaseKind, PriorityState, StepKind, ZoneKind};
use vizier_magic_wire::{
    CommandRejection, MagicCommand, MagicEngine, MagicOutcome, PuzzleCard, PuzzleSetup, Target,
    TargetSelection, ViewerProjection,
};

const A: PlayerId = PlayerId(1);
const B: PlayerId = PlayerId(2);
const PATROL: &str = "29423a9a-31a6-4605-8b49-a75895038a3a";
const BEAR: &str = "14c8f55d-d177-4c25-a931-ebeb9e6062a0";
const WURM: &str = "6a462a69-3e42-41de-a3aa-a488d9f38d69";
const SWAMP: &str = "56719f6a-1a6c-4c0a-8d21-18f7d7350b68";

fn fixture() -> (MagicEngine, u64) {
    let pack = wire_pack(include_str!("wicks-patrol-sources.jsonl"));
    let mut rows = vec![
        (PATROL, A, ZoneKind::Hand),
        (BEAR, A, ZoneKind::Battlefield),
        (WURM, B, ZoneKind::Battlefield),
        (SWAMP, B, ZoneKind::Battlefield),
        (BEAR, B, ZoneKind::Hand),
    ];
    rows.extend(std::iter::repeat_n((SWAMP, A, ZoneKind::Battlefield), 6));
    rows.extend(std::iter::repeat_n((BEAR, A, ZoneKind::Library), 6));
    rows.extend(std::iter::repeat_n((SWAMP, B, ZoneKind::Library), 6));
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
        MatchId([233; 16]),
        [233; 32],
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

fn bear(game: &MagicEngine, controller: PlayerId) -> ObjectId {
    let definition = game.card_pack().id_for_oracle(BEAR).unwrap();
    let flow = game.state().active_flow_context().unwrap();
    flow.objects().find_map(|(id, object)| {
        let is_bear = object.representation.card_like()
            .and_then(vizier_magic_wire::state::CardLikeRepresentation::card_definition)
            == Some(definition);
        (is_bear && matches!(&object.role, ObjectRole::Permanent(p) if p.base_controller == controller))
            .then_some(id)
    }).expect("printed bear controlled by player")
}

fn advance_to_target(game: &mut MagicEngine, id: &mut u64) {
    for _ in 0..8 {
        if game.pending_target_decision().is_some() {
            return;
        }
        let out = pass(game, id);
        assert!(
            matches!(out, MagicOutcome::Committed(_) | MagicOutcome::Suspended(_)),
            "waiting for reflexive target: {out:?}"
        );
    }
    panic!("missing reflexive target");
}

fn advance_to_opponent_main(game: &mut MagicEngine, id: &mut u64) {
    for _ in 0..100 {
        let flow = game.state().active_flow_context().unwrap();
        let turn = &flow.flow().turn;
        if turn.player.active() == Some(B)
            && turn.phase == PhaseKind::PrecombatMain
            && turn.step.is_none()
        {
            return;
        }
        let out = if turn.step == Some(StepKind::DeclareAttackers)
            && flow.flow().priority == PriorityState::Unavailable
        {
            let attacker = turn.player.active().unwrap();
            submit(
                game,
                id,
                attacker,
                MagicCommand::DeclareAttackers {
                    attackers: vec![],
                    defender: if attacker == A { B } else { A },
                    bands: vec![],
                    attacker_defenders: vec![],
                },
            )
        } else {
            pass(game, id)
        };
        assert!(
            matches!(out, MagicOutcome::Committed(_)),
            "advance to cleanup: {out:?}"
        );
    }
    panic!("opponent main phase not reached");
}

#[test]
fn printed_wicks_patrol_mill_and_reflexive_target_survive_recipient_roots() {
    let (initial, _) = fixture();
    for viewer in [A, B] {
        view_roundtrip_and_root(&initial, viewer, "wicks-patrol", "initial");
        let mut game = root(&initial, viewer).expect("initial serialized root");
        let mut id = 1000 + u64::from(viewer.0) * 100;
        tap_mana(&mut game, &mut id, A, SWAMP, 6);
        let patrol = object_in(&game, Some(A), ZoneKind::Hand, PATROL);
        let out = submit(
            &mut game,
            &mut id,
            A,
            MagicCommand::CastSpell { object: patrol },
        );
        finish_payment(&mut game, &mut id, out);
        for observer in [A, B] {
            view_roundtrip_and_root(&game, observer, "wicks-patrol", "spell on stack");
        }
        advance_to_target(&mut game, &mut id);
        assert_eq!(region(&game, A, ZoneKind::Graveyard).len(), 3);
        for observer in [A, B] {
            view_roundtrip_and_root(&game, observer, "wicks-patrol", "reflexive target");
        }
        let mut chooser = root(&game, A).expect("target authority root");
        let decision = chooser
            .pending_target_decision()
            .expect("reflexive target choice");
        let ours = bear(&chooser, A);
        let theirs = object_in(&chooser, None, ZoneKind::Battlefield, WURM);
        let land = object_in(&chooser, None, ZoneKind::Battlefield, SWAMP);
        assert!(decision.choose_single(Target::Object(ours)).is_none());
        assert!(decision.choose_single(Target::Object(land)).is_none());
        let legal = decision
            .choose_single(Target::Object(theirs))
            .expect("opponent creature");
        let forged = MagicCommand::ChooseTargets {
            decision_id: decision.id,
            decision_revision: decision.expected_revision,
            groups: vec![TargetSelection {
                group_id: decision.groups[0].id,
                targets: vec![Target::Object(ours)],
                divisions: vec![],
            }],
        };
        let mut rejected = chooser.clone();
        let before = rejected.state().clone();
        let mut pending_id = rejected.pending_command_id().unwrap().0;
        assert!(matches!(
            submit(&mut rejected, &mut pending_id, A, forged),
            MagicOutcome::Rejected(CommandRejection::IllegalTargetDecision)
        ));
        assert_eq!(rejected.state(), &before);
        assert!(
            chooser
                .player_view_action_for_command(
                    &mut ViewerProjection::for_player_view(B, 7),
                    B,
                    &legal
                )
                .is_err()
        );
        chooser
            .player_view_action_for_command(&mut ViewerProjection::for_player_view(A, 7), A, &legal)
            .expect("chooser can bind target capability");
        // Dispatch the wire-round-tripped recipient capability on a separate
        // independently reconstructed chooser, then continue its real trigger.
        let mut dispatched = chooser.clone();
        let mut projection = ViewerProjection::for_player_view(A, 7);
        let action = dispatched
            .player_view_action_for_command(&mut projection, A, &legal)
            .unwrap();
        let action = vizier_magic_wire::decode_recipient_action(
            &vizier_magic_wire::encode_recipient_action(&action),
        )
        .unwrap();
        let command_id = dispatched.pending_command_id().unwrap();
        assert!(
            dispatched
                .player_view_dispatch(
                    &mut ViewerProjection::for_player_view(B, 7),
                    &action,
                    ActorId(102),
                    command_id
                )
                .is_err()
        );
        let (meta, command) = dispatched
            .player_view_dispatch(&mut projection, &action, ActorId(101), command_id)
            .expect("dispatch encoded target");
        assert_eq!(command, legal);
        assert!(matches!(
            dispatched.submit(meta, command),
            MagicOutcome::Committed(_)
        ));
        assert!(
            dispatched
                .player_view_dispatch(
                    &mut projection,
                    &action,
                    ActorId(101),
                    ClientCommandId(command_id.0 + 1)
                )
                .is_err(),
            "stale target capability"
        );
        let mut dispatched_id = command_id.0 + 1;
        resolve(&mut dispatched, &mut dispatched_id);
        let wurm = object_in(&dispatched, None, ZoneKind::Battlefield, WURM);
        let reduced = dispatched.current_characteristics(wurm).unwrap();
        assert_eq!(reduced.power.unwrap().get(), 4);
        assert_eq!(reduced.toughness.unwrap().get(), 2);

        let mut pending_id = chooser.pending_command_id().unwrap().0;
        let out = submit(&mut chooser, &mut pending_id, A, legal);
        assert!(matches!(out, MagicOutcome::Committed(_)), "target: {out:?}");
        for observer in [A, B] {
            view_roundtrip_and_root(&chooser, observer, "wicks-patrol", "created trigger");
            let mut branch = root(&chooser, observer).expect("created trigger root");
            let mut next_id = 2000 + u64::from(observer.0) * 100;
            resolve(&mut branch, &mut next_id);
            assert_eq!(region(&branch, B, ZoneKind::Graveyard).len(), 0);
            let wurm = object_in(&branch, None, ZoneKind::Battlefield, WURM);
            let reduced = branch.current_characteristics(wurm).unwrap();
            assert_eq!(reduced.power.unwrap().get(), 4);
            assert_eq!(reduced.toughness.unwrap().get(), 2);
            assert_eq!(region(&branch, A, ZoneKind::Graveyard).len(), 3);
            let friendly = bear(&branch, A);
            let c = branch.current_characteristics(friendly).unwrap();
            assert_eq!(c.power.unwrap().get(), 2);
            assert_eq!(c.toughness.unwrap().get(), 2);
            for recipient in [A, B] {
                view_roundtrip_and_root(&branch, recipient, "wicks-patrol", "resolved");
            }
            advance_to_opponent_main(&mut branch, &mut next_id);
            let wurm = object_in(&branch, None, ZoneKind::Battlefield, WURM);
            let after_cleanup = branch.current_characteristics(wurm).unwrap();
            assert_eq!(after_cleanup.power.unwrap().get(), 6);
            assert_eq!(after_cleanup.toughness.unwrap().get(), 4);
            for recipient in [A, B] {
                view_roundtrip_and_root(&branch, recipient, "wicks-patrol", "after cleanup");
            }
        }
    }
}

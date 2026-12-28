//! Yathan Roadwatcher's cast-gated mill and reflexive target in recipient roots.
use crate::common::{finish_payment, pass, region, submit, view_roundtrip_and_root, wire_pack};
use crate::knight::{object_in, resolve, root, tap_mana};
use vizier_core::{ActorId, ClientCommandId, MatchId, PlayerId};
use vizier_magic_wire::state::{PhaseKind, ZoneKind};
use vizier_magic_wire::{
    CommandRejection, MagicCommand, MagicEngine, MagicOutcome, PuzzleCard, PuzzleSetup, Target,
    TargetSelection, ViewerProjection,
};

const A: PlayerId = PlayerId(1);
const B: PlayerId = PlayerId(2);
const ROADWATCHER: &str = "0c3d86b6-5dcd-4016-9b4a-d4f66b1e963f";
const BEAR: &str = "ec49dfcf-d16d-4621-af4b-4a6f09043221";
const CAT: &str = "c623bc4b-7fc1-4bc1-84e9-71c301dd402f";
const PLAINS: &str = "bc71ebf6-2056-41f7-be35-b2e5c34afa99";
const SWAMP: &str = "56719f6a-1a6c-4c0a-8d21-18f7d7350b68";
const FOREST: &str = "b34bb2dc-c1af-4d77-b0b3-a0fb342a5fc6";

fn game() -> (MagicEngine, u64) {
    let pack = wire_pack(include_str!("roadwatcher-sources.jsonl"));
    let mut rows = vec![
        (ROADWATCHER, A, ZoneKind::Hand),
        (ROADWATCHER, A, ZoneKind::Graveyard),
        (BEAR, A, ZoneKind::Graveyard),
        (BEAR, B, ZoneKind::Graveyard),
        (FOREST, A, ZoneKind::Graveyard),
        (PLAINS, A, ZoneKind::Battlefield),
        (PLAINS, A, ZoneKind::Battlefield),
        (SWAMP, A, ZoneKind::Battlefield),
        (FOREST, A, ZoneKind::Battlefield),
    ];
    for player in [A, B] {
        rows.extend(std::iter::repeat_n((CAT, player, ZoneKind::Library), 6));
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
        MatchId([232; 16]),
        [232; 32],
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

fn check_issued_cast(game: &MagicEngine, library_before: usize) {
    // Reconstruct both views before casting. The observer's hypothetical
    // knowledge does not grant authority to issue the caster's action.
    for viewer in [A, B] {
        view_roundtrip_and_root(game, viewer, "roadwatcher", "before issued cast");
        let mut branch = root(game, viewer).expect("pre-cast independent root");
        let card = object_in(&branch, Some(A), ZoneKind::Hand, ROADWATCHER);
        let command = MagicCommand::CastSpell { object: card };
        if viewer == B {
            assert!(
                branch
                    .player_view_action_for_command(
                        &mut ViewerProjection::for_player_view(B, 7),
                        B,
                        &command
                    )
                    .is_err(),
                "observer cannot issue the caster's hidden-hand action"
            );
            continue;
        }
        let mut projection = ViewerProjection::for_player_view(A, 7);
        let action = branch
            .player_view_action_for_command(&mut projection, A, &command)
            .expect("caster's root issues the cast");
        let bytes = vizier_magic_wire::encode_recipient_action(&action);
        let decoded = vizier_magic_wire::decode_recipient_action(&bytes).expect("cast action wire");
        assert_eq!(decoded, action);
        assert!(
            branch
                .player_view_dispatch(
                    &mut ViewerProjection::for_player_view(B, 7),
                    &decoded,
                    ActorId(102),
                    ClientCommandId(4000)
                )
                .is_err(),
            "opponent cannot dispatch the cast"
        );
        let (meta, bound) = branch
            .player_view_dispatch(
                &mut projection,
                &decoded,
                ActorId(101),
                ClientCommandId(4000),
            )
            .expect("dispatch decoded cast from caster root");
        assert_eq!(bound, command);
        let mut branch_id = 4000;
        let outcome = branch.submit(meta, bound);
        if matches!(outcome, MagicOutcome::Committed(_)) {
            branch_id += 1;
        }
        finish_payment(&mut branch, &mut branch_id, outcome);
        assert!(
            branch
                .player_view_dispatch(
                    &mut projection,
                    &decoded,
                    ActorId(101),
                    ClientCommandId(branch_id)
                )
                .is_err(),
            "the consumed cast action is stale"
        );
        for observer in [A, B] {
            view_roundtrip_and_root(&branch, observer, "roadwatcher", "issued cast on stack");
        }
        for _ in 0..8 {
            if branch.pending_target_decision().is_some() {
                break;
            }
            assert!(matches!(
                pass(&mut branch, &mut branch_id),
                MagicOutcome::Committed(_) | MagicOutcome::Suspended(_)
            ));
        }
        assert_eq!(
            region(&branch, A, ZoneKind::Library).len() + 4,
            library_before
        );
        let fresh = object_in(&branch, Some(A), ZoneKind::Graveyard, CAT);
        let decision = branch
            .pending_target_decision()
            .expect("cast continuation target");
        let choice = decision
            .choose_single(Target::Object(fresh))
            .expect("milled target");
        branch_id = branch.pending_command_id().unwrap().0;
        let outcome = submit(&mut branch, &mut branch_id, A, choice);
        finish_payment(&mut branch, &mut branch_id, outcome);
        resolve(&mut branch, &mut branch_id);
        let returned = object_in(&branch, None, ZoneKind::Battlefield, CAT);
        assert_eq!(
            branch.current_characteristics(returned).unwrap().controller,
            Some(A)
        );
        for observer in [A, B] {
            view_roundtrip_and_root(&branch, observer, "roadwatcher", "issued cast completed");
        }
    }
}

#[test]
fn printed_roadwatcher_mill_then_reflexive_target_survives_recipient_roots() {
    let (mut game, mut id) = game();
    for viewer in [A, B] {
        view_roundtrip_and_root(&game, viewer, "roadwatcher", "initial");
        root(&game, viewer).expect("initial independent root");
    }
    let library_before = region(&game, A, ZoneKind::Library).len();
    tap_mana(&mut game, &mut id, A, PLAINS, 2);
    tap_mana(&mut game, &mut id, A, SWAMP, 1);
    tap_mana(&mut game, &mut id, A, FOREST, 1);

    check_issued_cast(&game, library_before);

    let card = object_in(&game, Some(A), ZoneKind::Hand, ROADWATCHER);
    let outcome = submit(
        &mut game,
        &mut id,
        A,
        MagicCommand::CastSpell { object: card },
    );
    finish_payment(&mut game, &mut id, outcome);
    for viewer in [A, B] {
        view_roundtrip_and_root(&game, viewer, "roadwatcher", "cast spell");
    }
    for _ in 0..8 {
        if game.pending_target_decision().is_some() {
            break;
        }
        let outcome = pass(&mut game, &mut id);
        assert!(
            matches!(
                outcome,
                MagicOutcome::Committed(_) | MagicOutcome::Suspended(_)
            ),
            "advance: {outcome:?}"
        );
    }
    let decision = game
        .pending_target_decision()
        .expect("reflexive target after mill");
    assert_eq!(decision.player, A);
    assert_eq!(
        region(&game, A, ZoneKind::Library).len() + 4,
        library_before
    );
    let fresh = object_in(&game, Some(A), ZoneKind::Graveyard, CAT);
    let old = object_in(&game, Some(A), ZoneKind::Graveyard, BEAR);
    let theirs = object_in(&game, Some(B), ZoneKind::Graveyard, BEAR);
    let land = object_in(&game, Some(A), ZoneKind::Graveyard, FOREST);
    let large = object_in(&game, Some(A), ZoneKind::Graveyard, ROADWATCHER);
    assert!(decision.choose_single(Target::Object(fresh)).is_some());
    assert!(decision.choose_single(Target::Object(old)).is_some());
    for illegal in [theirs, land, large] {
        assert!(decision.choose_single(Target::Object(illegal)).is_none());
    }
    for viewer in [A, B] {
        view_roundtrip_and_root(&game, viewer, "roadwatcher", "reflexive target");
    }
    let mut chooser = root(&game, A).expect("chooser's pending root");
    let choice = chooser.pending_target_decision().unwrap();
    let illegal = object_in(&chooser, Some(B), ZoneKind::Graveyard, BEAR);
    let forged = MagicCommand::ChooseTargets {
        decision_id: choice.id,
        decision_revision: choice.expected_revision,
        groups: vec![TargetSelection {
            group_id: choice.groups[0].id,
            targets: vec![Target::Object(illegal)],
            divisions: vec![],
        }],
    };
    let mut rejected = chooser.clone();
    let before = rejected.state().clone();
    let mut command_id = rejected.pending_command_id().unwrap().0;
    assert!(matches!(
        submit(&mut rejected, &mut command_id, A, forged),
        MagicOutcome::Rejected(CommandRejection::IllegalTargetDecision)
    ));
    assert_eq!(rejected.state(), &before);
    let fresh = object_in(&chooser, Some(A), ZoneKind::Graveyard, CAT);
    let command = choice.choose_single(Target::Object(fresh)).unwrap();
    let mut projection = ViewerProjection::for_player_view(A, 7);
    let action = chooser
        .player_view_action_for_command(&mut projection, A, &command)
        .expect("recipient binds the chosen fresh target");
    let bytes = vizier_magic_wire::encode_recipient_action(&action);
    let action = vizier_magic_wire::decode_recipient_action(&bytes).expect("target action wire");
    assert!(
        chooser
            .player_view_action_for_command(
                &mut ViewerProjection::for_player_view(B, 7),
                B,
                &command,
            )
            .is_err(),
        "the opponent cannot bind the controller's reflexive target"
    );
    let mut command_id = chooser.pending_command_id().unwrap().0;
    assert!(
        chooser
            .player_view_dispatch(
                &mut ViewerProjection::for_player_view(B, 7),
                &action,
                ActorId(102),
                ClientCommandId(command_id)
            )
            .is_err(),
        "wrong authority"
    );
    let (meta, bound) = chooser
        .player_view_dispatch(
            &mut projection,
            &action,
            ActorId(101),
            ClientCommandId(command_id),
        )
        .expect("issued target dispatch");
    assert_eq!(bound, command);
    let outcome = chooser.submit(meta, bound);
    if matches!(outcome, MagicOutcome::Committed(_)) {
        command_id += 1;
    }
    finish_payment(&mut chooser, &mut command_id, outcome);
    assert!(
        chooser
            .player_view_dispatch(
                &mut projection,
                &action,
                ActorId(101),
                ClientCommandId(command_id)
            )
            .is_err(),
        "consumed target capability is stale"
    );
    for viewer in [A, B] {
        view_roundtrip_and_root(
            &chooser,
            viewer,
            "roadwatcher",
            "targeted reflexive trigger",
        );
        let mut branch = root(&chooser, viewer).expect("targeted trigger root");
        object_in(&branch, Some(A), ZoneKind::Graveyard, CAT);
        let mut id = 1000;
        resolve(&mut branch, &mut id);
        let returned = object_in(&branch, None, ZoneKind::Battlefield, CAT);
        assert_eq!(
            branch.current_characteristics(returned).unwrap().controller,
            Some(A)
        );
        for observer in [A, B] {
            view_roundtrip_and_root(&branch, observer, "roadwatcher", "completed return");
        }
    }
}

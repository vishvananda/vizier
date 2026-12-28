//! The printed entry trigger's private Forest search across recipient roots.
use crate::common::{finish_payment, pass, submit, view_roundtrip_and_root, wire_pack};
use crate::knight::{object_in, root, tap_mana};
use vizier_core::{ActorId, ClientCommandId, Hash256, MatchId, PlayerId};
use vizier_magic_wire::recipient::{CURSOR_SCHEMA, ObservationCursor, Position, StreamScope};
use vizier_magic_wire::state::{ObjectRole, PhaseKind, ZoneKind};
use vizier_magic_wire::{
    MagicCommand, MagicEngine, MagicOutcome, PuzzleCard, PuzzleSetup, SemanticLocation,
    SemanticRegionHandle, Target, TargetSelection, ViewerProjection,
};

const A: PlayerId = PlayerId(1);
const B: PlayerId = PlayerId(2);
const PRIMORDIAL: &str = "52b88034-bf0f-4d29-b776-40ce421f1107";
const FOREST: &str = "b34bb2dc-c1af-4d77-b0b3-a0fb342a5fc6";
const ARBOR: &str = "e996cd67-739c-40f4-b276-0042acf26c71";
const MOUNTAIN: &str = "a3fb7228-e76b-4e96-a40e-20b5fed75685";
const BEAR: &str = "14c8f55d-d177-4c25-a931-ebeb9e6062a0";

fn initial() -> (MagicEngine, u64) {
    let pack = wire_pack(include_str!("sylvan-primordial-sources.jsonl"));
    let mut rows = vec![
        (PRIMORDIAL, A, ZoneKind::Hand),
        (MOUNTAIN, B, ZoneKind::Battlefield),
        (BEAR, B, ZoneKind::Battlefield),
    ];
    rows.extend(std::iter::repeat_n((FOREST, A, ZoneKind::Battlefield), 7));
    rows.extend(std::iter::repeat_n((FOREST, A, ZoneKind::Library), 4));
    rows.extend(std::iter::repeat_n((ARBOR, A, ZoneKind::Library), 4));
    rows.extend(std::iter::repeat_n((MOUNTAIN, A, ZoneKind::Library), 4));
    rows.extend(std::iter::repeat_n((MOUNTAIN, B, ZoneKind::Library), 4));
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
        MatchId([238; 16]),
        [238; 32],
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

fn assert_private_search_view(game: &MagicEngine, viewer: PlayerId) {
    let cursor = ObservationCursor::new(
        StreamScope {
            session: game.match_id().0,
            recipient: viewer,
            rules: game.card_pack().ruleset().hash(),
            content: game.card_pack().canonical_hash(),
            schema: CURSOR_SCHEMA,
        },
        Position {
            sequence: 0,
            digest: Hash256::ZERO,
        },
    )
    .unwrap();
    let mut projection = ViewerProjection::for_player_view(viewer, 7);
    let view = game
        .player_view(&mut projection, cursor, |player, kind| {
            Some(SemanticLocation {
                region: SemanticRegionHandle(u64::from(player.0) * 10 + kind as u64 + 1),
                container: None,
            })
        })
        .unwrap();
    let bytes = vizier_magic_wire::encode_player_view(&view).unwrap();
    let decoded = vizier_magic_wire::decode_player_view(&bytes, game.card_pack()).unwrap();
    assert_eq!(decoded, view);
    let graph = decoded.recipient().graph();
    assert!(graph.pending);
    if viewer == A {
        assert!(graph.pending_object_group.is_some());
    } else {
        assert!(graph.pending_object_group.is_none());
        assert!(
            graph.visible_library.is_empty(),
            "opponent must not see searched library"
        );
    }
}

#[test]
fn printed_sylvan_primordial_private_search_in_independent_roots() {
    let (game, _) = initial();
    for viewer in [A, B] {
        view_roundtrip_and_root(&game, viewer, "Sylvan Primordial", "initial");
    }
    let mut game = root(&game, A).expect("initial caster root");
    let mut id = 1000;
    tap_mana(&mut game, &mut id, A, FOREST, 7);
    let primordial = object_in(&game, Some(A), ZoneKind::Hand, PRIMORDIAL);
    let outcome = submit(
        &mut game,
        &mut id,
        A,
        MagicCommand::CastSpell { object: primordial },
    );
    finish_payment(&mut game, &mut id, outcome);
    for _ in 0..8 {
        if game.pending_target_decision().is_some() {
            break;
        }
        let out = pass(&mut game, &mut id);
        assert!(
            matches!(out, MagicOutcome::Committed(_) | MagicOutcome::Suspended(_)),
            "entry target: {out:?}"
        );
    }
    let target = game.pending_target_decision().expect("entry target");
    assert_eq!(target.authority, A);
    let land = object_in(&game, None, ZoneKind::Battlefield, MOUNTAIN);
    let bear = object_in(&game, None, ZoneKind::Battlefield, BEAR);
    let [group] = target.groups.as_slice() else {
        panic!("one opponent target group")
    };
    assert!(group.legal_targets.contains(&Target::Object(land)));
    assert!(!group.legal_targets.contains(&Target::Object(bear)));
    let mut chooser = root(&game, A).expect("entry target chooser root");
    let target = chooser.pending_target_decision().unwrap();
    let group = &target.groups[0];
    let land = object_in(&chooser, None, ZoneKind::Battlefield, MOUNTAIN);
    let command = MagicCommand::ChooseTargets {
        decision_id: target.id,
        decision_revision: target.expected_revision,
        groups: vec![TargetSelection {
            group_id: group.id,
            targets: vec![Target::Object(land)],
            divisions: vec![],
        }],
    };
    chooser
        .player_view_action_for_command(&mut ViewerProjection::for_player_view(A, 7), A, &command)
        .expect("bind target");
    let mut id = chooser.pending_command_id().unwrap().0;
    let outcome = submit(&mut chooser, &mut id, A, command);
    finish_payment(&mut chooser, &mut id, outcome);
    for _ in 0..8 {
        if chooser.pending_object_group_decision().is_some() {
            break;
        }
        let out = pass(&mut chooser, &mut id);
        assert!(
            matches!(
                out,
                MagicOutcome::Committed(_) | MagicOutcome::SuspendedObjectGroup(_)
            ),
            "search: {out:?}"
        );
    }
    let decision = chooser
        .pending_object_group_decision()
        .expect("private library search");
    assert_eq!(decision.player, A);
    assert_eq!((decision.minimum, decision.maximum), (0, 1));
    let arbor = object_in(&chooser, Some(A), ZoneKind::Library, ARBOR);
    let wrong = object_in(&chooser, Some(A), ZoneKind::Library, MOUNTAIN);
    assert!(decision.candidates.contains(&arbor));
    assert!(!decision.candidates.contains(&wrong));
    for viewer in [A, B] {
        assert_private_search_view(&chooser, viewer);
        view_roundtrip_and_root(&chooser, viewer, "Sylvan Primordial", "private search");
    }
    assert!(
        root(&chooser, B).is_err(),
        "observer has no search authority"
    );
    for choose_arbor in [false, true] {
        let mut branch = root(&chooser, A).expect("search chooser root");
        let decision = branch.pending_object_group_decision().unwrap();
        let arbor = object_in(&branch, Some(A), ZoneKind::Library, ARBOR);
        let command = decision
            .choose(if choose_arbor { vec![arbor] } else { vec![] })
            .unwrap();
        branch
            .player_view_action_for_command(
                &mut ViewerProjection::for_player_view(A, 7),
                A,
                &command,
            )
            .expect("chooser binds search");
        assert!(
            branch
                .player_view_action_for_command(
                    &mut ViewerProjection::for_player_view(B, 7),
                    B,
                    &command
                )
                .is_err()
        );
        let mut dispatched = branch.clone();
        let mut projection = ViewerProjection::for_player_view(A, 7);
        let action = dispatched
            .player_view_action_for_command(&mut projection, A, &command)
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
        let (meta, bound) = dispatched
            .player_view_dispatch(&mut projection, &action, ActorId(101), command_id)
            .expect("dispatch encoded private selection");
        assert_eq!(bound, command);
        assert!(matches!(
            dispatched.submit(meta, bound),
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
            "stale private selection"
        );
        object_in(&dispatched, Some(B), ZoneKind::Graveyard, MOUNTAIN);
        if choose_arbor {
            let entered = object_in(&dispatched, None, ZoneKind::Battlefield, ARBOR);
            let flow = dispatched.state().active_flow_context().unwrap();
            let (_, state) = flow.objects().find(|(id, _)| *id == entered).unwrap();
            assert!(matches!(&state.role, ObjectRole::Permanent(permanent) if permanent.tapped));
        }
        for viewer in [A, B] {
            view_roundtrip_and_root(
                &dispatched,
                viewer,
                "Sylvan Primordial",
                "encoded search completed",
            );
        }

        let mut id = branch.pending_command_id().unwrap().0;
        let outcome = submit(&mut branch, &mut id, A, command.clone());
        assert!(
            matches!(outcome, MagicOutcome::Committed(_)),
            "search answer: {outcome:?}"
        );
        assert!(
            matches!(
                submit(&mut branch, &mut id, A, command),
                MagicOutcome::Rejected(_)
            ),
            "stale answer must fail"
        );
        object_in(&branch, Some(B), ZoneKind::Graveyard, MOUNTAIN);
        if choose_arbor {
            let entered = object_in(&branch, None, ZoneKind::Battlefield, ARBOR);
            let flow = branch.state().active_flow_context().unwrap();
            let (_, state) = flow.objects().find(|(id, _)| *id == entered).unwrap();
            assert!(matches!(&state.role, ObjectRole::Permanent(permanent) if permanent.tapped));
            assert_eq!(
                branch.current_characteristics(entered).unwrap().controller,
                Some(A)
            );
        }
        for viewer in [A, B] {
            view_roundtrip_and_root(&branch, viewer, "Sylvan Primordial", "completed search");
        }
    }
}

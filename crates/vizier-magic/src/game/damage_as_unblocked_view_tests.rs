//! Use the wire crate's engine throughout: a unit-test engine has a different Rust type.
use crate::game::hand_discard_player_view_tests::{
    pass, submit, view_roundtrip_and_root, wire_pack,
};
use vizier_core::{ActorId, ClientCommandId, MatchId, PlayerId};
use vizier_magic_wire::state::ZoneKind;
use vizier_magic_wire::{
    BlockAssignment, CombatDamageChoice, CombatDamageTarget, MagicCommand, MagicEngine,
    MagicOutcome, PuzzleCard, PuzzleSetup, ViewerProjection,
};

fn views(engine: &MagicEngine, stage: &str) {
    for player in [PlayerId(1), PlayerId(2)] {
        view_roundtrip_and_root(engine, player, "assign-as-unblocked", stage);
    }
}

pub(super) fn assignment_views_roundtrip_roots_and_bind_issued_choices() {
    for accept in [true, false] {
        let source = format!(
            "{}\n{}",
            serde_json::json!({
                "oracle_id":"00000000-0000-4000-8000-00000000f722", "name":"Generic Assignment Subject",
                "layout":"normal", "type_line":"Creature", "power":"3", "toughness":"6",
                "oracle_text":format!("Haste\n{}", super::TEXT)
            }),
            serde_json::json!({
                "oracle_id":"00000000-0000-4000-8000-00000000f723", "name":"Generic Assignment Blocker",
                "layout":"normal", "type_line":"Creature", "power":"1", "toughness":"6", "oracle_text":""
            })
        );
        let pack = wire_pack(&source);
        let cards = [
            ("Generic Assignment Subject", PlayerId(1)),
            ("Generic Assignment Blocker", PlayerId(2)),
        ]
        .map(|(name, owner)| PuzzleCard {
            definition: pack.id_for_name(name).unwrap(),
            owner,
            zone: ZoneKind::Battlefield,
            tapped: false,
            plus_one_counters: 0,
            attached_to: None,
        })
        .to_vec();
        let mut engine = MagicEngine::new_puzzle(
            MatchId([162; 16]),
            [162; 32],
            pack,
            &PuzzleSetup {
                life: [20, 20],
                cards,
            },
        )
        .unwrap();
        views(&engine, "initial");
        let mut id = 1;
        for _ in 0..4 {
            assert!(matches!(
                pass(&mut engine, &mut id),
                MagicOutcome::Committed(_)
            ));
        }
        let context = engine.state().active_flow_context().unwrap();
        let battlefield = context
            .objects_in(context.location(ZoneKind::Battlefield, None).unwrap())
            .unwrap();
        let (subject, blocker) = (battlefield[0], battlefield[1]);
        assert!(matches!(
            submit(
                &mut engine,
                &mut id,
                PlayerId(1),
                MagicCommand::DeclareAttackers {
                    attackers: vec![subject],
                    defender: PlayerId(2),
                    bands: Vec::new(),
                    attacker_defenders: Vec::new(),
                }
            ),
            MagicOutcome::Committed(_)
        ));
        for _ in 0..2 {
            assert!(matches!(
                pass(&mut engine, &mut id),
                MagicOutcome::Committed(_)
            ));
        }
        assert!(matches!(
            submit(
                &mut engine,
                &mut id,
                PlayerId(2),
                MagicCommand::DeclareBlockers {
                    blocks: vec![BlockAssignment {
                        blocker,
                        attacker: subject
                    }],
                }
            ),
            MagicOutcome::Committed(_)
        ));
        views(&engine, "blocked");
        for _ in 0..2 {
            assert!(matches!(
                pass(&mut engine, &mut id),
                MagicOutcome::Committed(_)
            ));
        }
        views(&engine, "pending assignment");
        let mut projection = ViewerProjection::for_player_view(PlayerId(1), 7);
        let command = MagicCommand::AssignCombatDamage {
            assignments: vec![CombatDamageChoice {
                source: subject,
                recipient: if accept {
                    CombatDamageTarget::Player(PlayerId(2))
                } else {
                    CombatDamageTarget::Object(blocker)
                },
                amount: 3,
            }],
        };
        let action = engine
            .player_view_action_for_command(&mut projection, PlayerId(1), &command)
            .unwrap();
        let (meta, bound) = engine
            .player_view_dispatch(&mut projection, &action, ActorId(101), ClientCommandId(id))
            .unwrap();
        assert!(matches!(
            engine.submit(meta, bound),
            MagicOutcome::Committed(_)
        ));
        views(&engine, "resolved");
    }
}

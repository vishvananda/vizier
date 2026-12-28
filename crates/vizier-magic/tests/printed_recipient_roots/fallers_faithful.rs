//! Faller's Faithful entry targeting and last-known controller from recipient roots.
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
const FAITHFUL: &str = "df7500e8-76b4-49b3-a427-9a28ffa14637";
const BEAR: &str = "14c8f55d-d177-4c25-a931-ebeb9e6062a0";
const SWAMP: &str = "56719f6a-1a6c-4c0a-8d21-18f7d7350b68";

fn initial() -> MagicEngine {
    let sources = format!(
        "{}\n{}",
        include_str!("fallers_faithful_source.jsonl"),
        include_str!("cry-sources.jsonl")
    );
    let pack = wire_pack(&sources);
    let mut rows = vec![
        (FAITHFUL, A, ZoneKind::Hand),
        (BEAR, B, ZoneKind::Battlefield),
    ];
    rows.extend(std::iter::repeat_n((SWAMP, A, ZoneKind::Battlefield), 3));
    for player in [A, B] {
        rows.extend(std::iter::repeat_n((SWAMP, player, ZoneKind::Library), 5));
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
    while {
        let turn = &game.state().active_flow_context().unwrap().flow().turn;
        turn.phase != PhaseKind::PrecombatMain || turn.step.is_some()
    } {
        assert!(matches!(
            pass(&mut game, &mut id),
            MagicOutcome::Committed(_)
        ));
    }
    game
}

#[test]
fn printed_fallers_faithful_optional_target_and_draw_from_both_recipient_roots() {
    let game = initial();
    for viewer in [A, B] {
        view_roundtrip_and_root(&game, viewer, "fallers-faithful", "initial");
        for select_target in [false, true] {
            let mut branch = root(&game, viewer).expect("initial independent recipient root");
            let mut id = 1000;
            let before_a = region(&branch, A, ZoneKind::Hand).len();
            let before_b = region(&branch, B, ZoneKind::Hand).len();
            tap_mana(&mut branch, &mut id, A, SWAMP, 3);
            let source = object_in(&branch, Some(A), ZoneKind::Hand, FAITHFUL);
            let outcome = submit(
                &mut branch,
                &mut id,
                A,
                MagicCommand::CastSpell { object: source },
            );
            finish_payment(&mut branch, &mut id, outcome);
            for _ in 0..8 {
                if branch.pending_target_decision().is_some() {
                    break;
                }
                assert!(matches!(
                    pass(&mut branch, &mut id),
                    MagicOutcome::Committed(_) | MagicOutcome::Suspended(_)
                ));
            }
            let choice = branch
                .pending_target_decision()
                .expect("entry trigger target decision");
            let source = object_in(&branch, None, ZoneKind::Battlefield, FAITHFUL);
            let bear = object_in(&branch, None, ZoneKind::Battlefield, BEAR);
            assert!(
                choice.choose_single(Target::Object(source)).is_none(),
                "other excludes the source"
            );
            assert!(choice.choose_single(Target::Object(bear)).is_some());
            for observer in [A, B] {
                view_roundtrip_and_root(&branch, observer, "fallers-faithful", "pending target");
            }
            let mut chooser = root(&branch, A).expect("chooser's pending independent root");
            let choice = chooser.pending_target_decision().unwrap();
            let own_source = object_in(&chooser, None, ZoneKind::Battlefield, FAITHFUL);
            let forged = MagicCommand::ChooseTargets {
                decision_id: choice.id,
                decision_revision: choice.expected_revision,
                groups: vec![TargetSelection {
                    group_id: choice.groups[0].id,
                    targets: vec![Target::Object(own_source)],
                    divisions: vec![],
                }],
            };
            let mut rejected = chooser.clone();
            let before = rejected.state().clone();
            let mut forged_id = rejected.pending_command_id().unwrap().0;
            assert!(
                matches!(
                    submit(&mut rejected, &mut forged_id, A, forged),
                    MagicOutcome::Rejected(CommandRejection::IllegalTargetDecision)
                ),
                "the printed other-creature restriction rejects a forged self target"
            );
            assert_eq!(rejected.state(), &before);
            let command = if select_target {
                let bear = object_in(&chooser, None, ZoneKind::Battlefield, BEAR);
                choice.choose_single(Target::Object(bear)).unwrap()
            } else {
                MagicCommand::ChooseTargets {
                    decision_id: choice.id,
                    decision_revision: choice.expected_revision,
                    groups: vec![TargetSelection {
                        group_id: choice.groups[0].id,
                        targets: vec![],
                        divisions: vec![],
                    }],
                }
            };
            let mut projection = ViewerProjection::for_player_view(A, 7);
            let action = chooser
                .player_view_action_for_command(&mut projection, A, &command)
                .expect("chooser binds issued decision");
            let bytes = vizier_magic_wire::encode_recipient_action(&action);
            let action =
                vizier_magic_wire::decode_recipient_action(&bytes).expect("target action wire");
            assert!(
                chooser
                    .player_view_action_for_command(
                        &mut ViewerProjection::for_player_view(B, 7),
                        B,
                        &command
                    )
                    .is_err(),
                "opponent has no choice authority"
            );
            id = chooser.pending_command_id().unwrap().0;
            assert!(
                chooser
                    .player_view_dispatch(
                        &mut ViewerProjection::for_player_view(B, 7),
                        &action,
                        ActorId(102),
                        ClientCommandId(id)
                    )
                    .is_err(),
                "wrong authority"
            );
            let (meta, bound) = chooser
                .player_view_dispatch(&mut projection, &action, ActorId(101), ClientCommandId(id))
                .expect("issued target dispatch");
            assert_eq!(bound, command);
            assert!(matches!(
                chooser.submit(meta, bound),
                MagicOutcome::Committed(_)
            ));
            id += 1;
            assert!(
                chooser
                    .player_view_dispatch(
                        &mut projection,
                        &action,
                        ActorId(101),
                        ClientCommandId(id)
                    )
                    .is_err(),
                "consumed target capability is stale"
            );
            for observer in [A, B] {
                view_roundtrip_and_root(&chooser, observer, "fallers-faithful", "trigger on stack");
            }
            resolve(&mut chooser, &mut id);
            assert_eq!(region(&chooser, A, ZoneKind::Hand).len() + 1, before_a);
            assert_eq!(
                region(&chooser, B, ZoneKind::Hand).len(),
                before_b + if select_target { 2 } else { 0 }
            );
            if select_target {
                object_in(&chooser, Some(B), ZoneKind::Graveyard, BEAR);
            } else {
                object_in(&chooser, None, ZoneKind::Battlefield, BEAR);
            }
            for observer in [A, B] {
                view_roundtrip_and_root(&chooser, observer, "fallers-faithful", "completed");
                let completed = root(&chooser, observer).expect("completed root");
                assert_eq!(
                    region(&completed, B, ZoneKind::Hand).len(),
                    before_b + if select_target { 2 } else { 0 }
                );
            }
        }
    }
}

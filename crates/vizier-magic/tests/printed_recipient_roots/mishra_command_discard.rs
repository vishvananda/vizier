//! The target player's private discard survives wire reconstruction.
use crate::common::{finish_payment, pass, region, submit, view_roundtrip_and_root, wire_pack};
use crate::knight::{object_in, root, tap_mana};
use vizier_core::{Hash256, MatchId, PlayerId};
use vizier_magic_wire::recipient::{CURSOR_SCHEMA, ObservationCursor, Position, StreamScope};
use vizier_magic_wire::state::{PhaseKind, ZoneKind};
use vizier_magic_wire::{
    MagicCommand, MagicEngine, MagicOutcome, PuzzleCard, PuzzleSetup, Target, TargetSelection,
    ViewerProjection,
};

const A: PlayerId = PlayerId(1);
const B: PlayerId = PlayerId(2);
const SPELL: &str = "25434ea3-bcfa-4dae-a16e-10ab87ce32af";
const BEAR: &str = "14c8f55d-d177-4c25-a931-ebeb9e6062a0";
const MOUNTAIN: &str = "a3fb7228-e76b-4e96-a40e-20b5fed75685";
const SWAMP: &str = "56719f6a-1a6c-4c0a-8d21-18f7d7350b68";

fn pending_discard() -> (MagicEngine, u64) {
    let pack = wire_pack(include_str!("mishra-command-sources.jsonl"));
    let mut rows = vec![
        (SPELL, A, ZoneKind::Hand),
        (BEAR, A, ZoneKind::Battlefield),
        (SWAMP, B, ZoneKind::Hand),
    ];
    rows.extend(std::iter::repeat_n((MOUNTAIN, A, ZoneKind::Battlefield), 3));
    for player in [A, B] {
        rows.extend(std::iter::repeat_n(
            (MOUNTAIN, player, ZoneKind::Library),
            4,
        ));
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
        MatchId([179; 16]),
        [179; 32],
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
    tap_mana(&mut game, &mut id, A, MOUNTAIN, 3);
    let spell = object_in(&game, Some(A), ZoneKind::Hand, SPELL);
    let mut outcome = submit(
        &mut game,
        &mut id,
        A,
        MagicCommand::CastSpell { object: spell },
    );
    let mut target_index = 0;
    loop {
        outcome = match outcome {
            MagicOutcome::SuspendedModes(choice) => {
                let command = choice
                    .choose_modes(vec![choice.modes[0], choice.modes[1]])
                    .unwrap();
                id = game.pending_command_id().unwrap().0;
                submit(&mut game, &mut id, A, command)
            }
            MagicOutcome::SuspendedVariables(choice) => {
                id = game.pending_command_id().unwrap().0;
                submit(&mut game, &mut id, A, choice.choose_x(2.into()).unwrap())
            }
            MagicOutcome::Suspended(choice) => {
                let bear = object_in(&game, None, ZoneKind::Battlefield, BEAR);
                let groups = choice
                    .groups
                    .iter()
                    .map(|group| {
                        let target = if target_index == 0 {
                            Target::Player(B)
                        } else {
                            Target::Object(bear)
                        };
                        assert!(group.legal_targets.contains(&target));
                        target_index += 1;
                        TargetSelection {
                            group_id: group.id,
                            targets: vec![target],
                            divisions: vec![],
                        }
                    })
                    .collect();
                id = game.pending_command_id().unwrap().0;
                submit(
                    &mut game,
                    &mut id,
                    A,
                    MagicCommand::ChooseTargets {
                        decision_id: choice.id,
                        decision_revision: choice.expected_revision,
                        groups,
                    },
                )
            }
            MagicOutcome::SuspendedPayment(payment) => {
                finish_payment(&mut game, &mut id, MagicOutcome::SuspendedPayment(payment));
                break;
            }
            MagicOutcome::Committed(_) => break,
            MagicOutcome::SuspendedValueChoice(_)
            | MagicOutcome::Rejected(_)
            | MagicOutcome::SuspendedObjectChoice(_)
            | MagicOutcome::SuspendedTapState(_)
            | MagicOutcome::SuspendedBasicLandType(_)
            | MagicOutcome::SuspendedTextWord(_)
            | MagicOutcome::SuspendedManaAbility(_)
            | MagicOutcome::SuspendedDamageOrder(_)
            | MagicOutcome::SuspendedReplacement(_)
            | MagicOutcome::SuspendedObjectGroup(_)
            | MagicOutcome::SuspendedProliferate(_)
            | MagicOutcome::SuspendedVenture(_)
            | MagicOutcome::SuspendedComponent(_)
            | MagicOutcome::SuspendedDiscardPlacement(_)
            | MagicOutcome::DecisionAborted
            | MagicOutcome::WorkYield(_)
            | MagicOutcome::Faulted(_) => panic!("unexpected command announcement"),
        };
    }
    assert_eq!(target_index, 2);
    for _ in 0..6 {
        if let Some(choice) = game.pending_value_decision() {
            assert_eq!(choice.player, B);
            assert!(
                choice
                    .candidates
                    .contains(&vizier_magic_wire::state::DecisionValue::Bool(true))
            );
            id = game.pending_command_id().unwrap().0;
            let outcome = submit(
                &mut game,
                &mut id,
                B,
                MagicCommand::ChooseValue {
                    decision_id: choice.id,
                    decision_revision: choice.expected_revision,
                    value: vizier_magic_wire::state::DecisionValue::Bool(true),
                },
            );
            assert!(
                matches!(
                    outcome,
                    MagicOutcome::Committed(_)
                        | MagicOutcome::SuspendedObjectGroup(_)
                        | MagicOutcome::SuspendedObjectChoice(_)
                ),
                "optional discard: {outcome:?}"
            );
            continue;
        }
        if game.pending_object_group_decision().is_some()
            || game.pending_object_choice_decision().is_some()
        {
            break;
        }
        let outcome = pass(&mut game, &mut id);
        assert!(
            matches!(
                outcome,
                MagicOutcome::Committed(_)
                    | MagicOutcome::SuspendedValueChoice(_)
                    | MagicOutcome::SuspendedObjectGroup(_)
                    | MagicOutcome::SuspendedObjectChoice(_)
            ),
            "{outcome:?}"
        );
    }
    assert!(
        game.pending_object_group_decision().is_some()
            || game.pending_object_choice_decision().is_some(),
        "targeted player must choose discards"
    );
    (game, id)
}

fn discard_command(game: &MagicEngine, valid: bool) -> MagicCommand {
    let selected = if valid {
        object_in(game, Some(B), ZoneKind::Hand, SWAMP)
    } else {
        object_in(game, None, ZoneKind::Battlefield, BEAR)
    };
    if let Some(choice) = game.pending_object_group_decision() {
        assert_eq!(choice.player, B);
        MagicCommand::ChooseObjectGroup {
            decision_id: choice.id,
            decision_revision: choice.expected_revision,
            objects: vec![selected],
        }
    } else {
        let choice = game
            .pending_object_choice_decision()
            .expect("discard decision");
        assert_eq!(choice.player, B);
        MagicCommand::ChooseObject {
            decision_id: choice.id,
            decision_revision: choice.expected_revision,
            object: selected,
        }
    }
}

fn assert_observer_redacted(game: &MagicEngine) {
    let cursor = ObservationCursor::new(
        StreamScope {
            session: game.match_id().0,
            recipient: A,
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
    let mut projection = ViewerProjection::for_player_view(A, 7);
    let view = game
        .player_view(&mut projection, cursor, |player, kind| {
            Some(vizier_magic_wire::SemanticLocation {
                region: vizier_magic_wire::SemanticRegionHandle(
                    u64::from(player.0) * 10 + kind as u64 + 1,
                ),
                container: None,
            })
        })
        .unwrap();
    let bytes = vizier_magic_wire::encode_player_view(&view).unwrap();
    let decoded = vizier_magic_wire::decode_player_view(&bytes, game.card_pack()).unwrap();
    assert_eq!(decoded, view);
    let graph = decoded.recipient().graph();
    assert!(graph.visible_other_hands.is_empty());
    if let Some(choice) = &graph.pending_object_group {
        assert!(choice.candidates.is_empty());
    }
    if let Some(choice) = &graph.pending_object_choice {
        assert!(choice.candidates.is_empty());
    }
}

fn finish_discard(game: &mut MagicEngine, id: &mut u64) {
    let wrong = discard_command(game, false);
    *id = game.pending_command_id().unwrap().0;
    assert!(
        matches!(submit(game, id, B, wrong), MagicOutcome::Rejected(_)),
        "a battlefield object cannot substitute for a discard"
    );
    let command = discard_command(game, true);
    game.player_view_action_for_command(&mut ViewerProjection::for_player_view(B, 7), B, &command)
        .expect("chooser binds issued action");
    assert!(
        game.player_view_action_for_command(
            &mut ViewerProjection::for_player_view(A, 7),
            A,
            &command
        )
        .is_err()
    );
    *id = game.pending_command_id().unwrap().0;
    assert!(matches!(
        submit(game, id, B, command.clone()),
        MagicOutcome::Committed(_)
    ));
    assert!(
        matches!(submit(game, id, B, command), MagicOutcome::Rejected(_)),
        "completed choice is stale"
    );
    object_in(game, Some(B), ZoneKind::Graveyard, SWAMP);
    object_in(game, Some(B), ZoneKind::Hand, MOUNTAIN);
    assert_eq!(region(game, B, ZoneKind::Hand).len(), 1);
    assert_eq!(region(game, B, ZoneKind::Library).len(), 3);
    assert_eq!(
        region(game, A, ZoneKind::Graveyard).len(),
        2,
        "the creature damage mode also resolved"
    );
}

#[test]
fn printed_mishra_private_discard_resumes_from_serialized_chooser_root() {
    let (mut native, mut id) = pending_discard();
    for viewer in [A, B] {
        view_roundtrip_and_root(&native, viewer, "mishra-command", "private-discard");
    }
    assert_observer_redacted(&native);
    let mut branch = root(&native, B).expect("chooser root at discard");
    let mut bid = branch.pending_command_id().unwrap().0;
    finish_discard(&mut branch, &mut bid);
    root(&branch, B).expect("chooser root after draw");
    finish_discard(&mut native, &mut id);
}

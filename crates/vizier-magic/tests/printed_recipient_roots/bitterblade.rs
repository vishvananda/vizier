//! Printed exert, its reflexive trigger, and ordinary combat from recipient roots.
use crate::common::{issued, pass, submit, wire_pack};
use crate::knight::{object_in, root};
use vizier_core::{MatchId, ObjectId, PlayerId};
use vizier_magic_wire::state::{ObjectRole, PriorityState, StepKind, ZoneKind};
use vizier_magic_wire::{
    BlockAssignment, MagicCommand, MagicEngine, MagicOutcome, PuzzleCard, PuzzleSetup,
    SimulationError, ViewerProjection,
};

const A: PlayerId = PlayerId(1);
const B: PlayerId = PlayerId(2);
const WARRIOR: &str = "55b308b2-6e5b-438e-afee-d9b7d4960322";
const TURTLE: &str = "f84c30e7-2ea8-43ff-9356-1f907558cfd9";
const SWAMP: &str = "56719f6a-1a6c-4c0a-8d21-18f7d7350b68";

fn object(game: &MagicEngine, oracle: &str) -> ObjectId {
    object_in(game, None, ZoneKind::Battlefield, oracle)
}

fn stats(game: &MagicEngine) -> (i64, i64, bool, bool) {
    let id = object(game, WARRIOR);
    let characteristics = game.current_characteristics(id).unwrap();
    let keyword = game
        .card_pack()
        .catalog()
        .registries
        .keywords
        .id_for("Deathtouch")
        .unwrap();
    let ctx = game.state().active_flow_context().unwrap();
    let row = ctx.objects().find(|(found, _)| *found == id).unwrap().1;
    let ObjectRole::Permanent(permanent) = &row.role else {
        panic!("Warrior permanent")
    };
    (
        characteristics.power.unwrap().get(),
        characteristics.toughness.unwrap().get(),
        characteristics.keywords.contains(&keyword),
        permanent.tapped,
    )
}

fn stack_count(game: &MagicEngine) -> usize {
    let ctx = game.state().active_flow_context().unwrap();
    ctx.objects_in(ctx.location(ZoneKind::Stack, None).unwrap())
        .unwrap()
        .len()
}

fn fixture() -> (MagicEngine, u64) {
    let pack = wire_pack(include_str!("bitterblade-sources.jsonl"));
    let mut rows = vec![
        (WARRIOR, A, ZoneKind::Battlefield),
        (TURTLE, B, ZoneKind::Battlefield),
    ];
    for player in [A, B] {
        rows.extend(std::iter::repeat_n((SWAMP, player, ZoneKind::Library), 4));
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
        MatchId([187; 16]),
        [187; 32],
        pack,
        &PuzzleSetup {
            life: [20, 20],
            cards,
        },
    )
    .unwrap();
    let mut id = 1;
    for _ in 0..10 {
        if game.state().active_flow_context().unwrap().flow().turn.step
            == Some(StepKind::DeclareAttackers)
        {
            return (game, id);
        }
        assert!(matches!(
            pass(&mut game, &mut id),
            MagicOutcome::Committed(_)
        ));
    }
    panic!("missing attack declaration")
}

fn declare(game: &mut MagicEngine, id: &mut u64) {
    let attacker = object(game, WARRIOR);
    let command = MagicCommand::DeclareAttackers {
        attackers: vec![attacker],
        defender: B,
        bands: Vec::new(),
        attacker_defenders: Vec::new(),
    };
    let result = issued(game, id, A, &command);
    assert!(
        matches!(result, MagicOutcome::SuspendedObjectGroup(_)),
        "exert choice: {result:?}"
    );
    let decision = game.pending_object_group_decision().unwrap();
    assert_eq!(decision.player, A);
    assert_eq!(decision.minimum, 0);
    assert_eq!(decision.maximum, 1);
    assert_eq!(decision.candidates, vec![attacker]);
    assert_eq!(stats(game), (2, 2, false, false));
}

fn choose(game: &mut MagicEngine, exert: bool) {
    let attacker = object(game, WARRIOR);
    let choice = game.pending_object_group_decision().unwrap();
    let command = choice
        .choose(if exert { vec![attacker] } else { Vec::new() })
        .unwrap();
    assert!(
        game.player_view_action_for_command(
            &mut ViewerProjection::for_player_view(B, 7),
            B,
            &command
        )
        .is_err()
    );
    let mut id = game.pending_command_id().unwrap().0;
    let result = issued(game, &mut id, A, &command);
    assert!(
        matches!(result, MagicOutcome::Committed(_)),
        "exert selection: {result:?}"
    );
    assert_eq!(stats(game), (2, 2, false, true));
    assert_eq!(stack_count(game), usize::from(exert));
}

fn resolve(game: &mut MagicEngine, exert: bool) {
    let mut id = 5000;
    if exert {
        for _ in 0..2 {
            assert!(matches!(pass(game, &mut id), MagicOutcome::Committed(_)));
        }
    }
    assert_eq!(stack_count(game), 0);
    assert_eq!(stats(game), (if exert { 3 } else { 2 }, 2, exert, true));
}

fn combat(game: &mut MagicEngine, exert: bool) {
    let mut id = 6000;
    for _ in 0..8 {
        let flow = game.state().active_flow_context().unwrap();
        if flow.flow().turn.step == Some(StepKind::DeclareBlockers)
            && flow.flow().priority == PriorityState::Unavailable
        {
            break;
        }
        let outcome = pass(game, &mut id);
        assert!(
            matches!(outcome, MagicOutcome::Committed(_)),
            "advance to block: {outcome:?}"
        );
    }
    let command = MagicCommand::DeclareBlockers {
        blocks: vec![BlockAssignment {
            blocker: object(game, TURTLE),
            attacker: object(game, WARRIOR),
        }],
    };
    let result = issued(game, &mut id, B, &command);
    assert!(
        matches!(result, MagicOutcome::Committed(_)),
        "block: {result:?}"
    );
    for _ in 0..2 {
        assert!(matches!(pass(game, &mut id), MagicOutcome::Committed(_)));
    }
    let zone = if exert {
        ZoneKind::Graveyard
    } else {
        ZoneKind::Battlefield
    };
    let owner = if exert { Some(B) } else { None };
    object_in(game, owner, zone, TURTLE);
    assert_eq!(stats(game).0, if exert { 3 } else { 2 });
    for viewer in [A, B] {
        let restored = root(game, viewer).expect("post-combat serialized recipient root");
        object_in(&restored, owner, zone, TURTLE);
        assert_eq!(stats(&restored).0, if exert { 3 } else { 2 });
    }
}

#[test]
fn printed_bitterblade_exert_and_decline_through_serialized_recipient_roots() {
    for exert in [false, true] {
        let (game, _) = fixture();
        assert_eq!(stats(&game), (2, 2, false, false));
        for viewer in [A, B] {
            let mut branch = root(&game, viewer).expect("initial serialized recipient root");
            let mut id = 1000 + u64::from(viewer.0) * 100;
            declare(&mut branch, &mut id);
            let mut forged = root(&branch, A).expect("pending root for invalid selection");
            let pending = forged.pending_object_group_decision().unwrap();
            let warrior = object(&forged, WARRIOR);
            let before = forged.state().clone();
            let mut bad_id = forged.pending_command_id().unwrap().0;
            let result = submit(
                &mut forged,
                &mut bad_id,
                A,
                MagicCommand::ChooseObjectGroup {
                    decision_id: pending.id,
                    decision_revision: pending.expected_revision,
                    objects: vec![warrior, warrior],
                },
            );
            assert!(
                matches!(result, MagicOutcome::Rejected(_)),
                "duplicate selection: {result:?}"
            );
            assert_eq!(forged.state(), &before);
            let stale = MagicCommand::ChooseObjectGroup {
                decision_id: pending.id,
                decision_revision: vizier_core::StateRevision(pending.expected_revision.0 + 1),
                objects: vec![warrior],
            };
            let result = submit(&mut forged, &mut bad_id, A, stale);
            assert!(
                matches!(result, MagicOutcome::Rejected(_)),
                "wrong revision: {result:?}"
            );
            assert_eq!(forged.state(), &before);
            let mut chooser = root(&branch, A).expect("chooser's serialized pending root");
            match root(&branch, B) {
                Ok(observer) => {
                    if let Some(choice) = observer.pending_object_group_decision() {
                        let command = choice.choose(Vec::new()).unwrap();
                        assert!(
                            observer
                                .player_view_action_for_command(
                                    &mut ViewerProjection::for_player_view(B, 7),
                                    B,
                                    &command
                                )
                                .is_err()
                        );
                    }
                }
                Err(SimulationError::IncompleteKnowledge) => {}
                Err(error) => panic!("observer pending root: {error:?}"),
            }
            choose(&mut chooser, exert);
            for recipient in [A, B] {
                let mut trigger =
                    root(&chooser, recipient).expect("post-selection serialized root");
                assert_eq!(stack_count(&trigger), usize::from(exert));
                resolve(&mut trigger, exert);
                for final_viewer in [A, B] {
                    let mut completed =
                        root(&trigger, final_viewer).expect("resolved serialized root");
                    assert_eq!(
                        stats(&completed),
                        (if exert { 3 } else { 2 }, 2, exert, true)
                    );
                    combat(&mut completed, exert);
                }
            }
        }
        assert_eq!(stats(&game), (2, 2, false, false));
    }
}

fn advance_to_next_main(game: &mut MagicEngine, id: &mut u64, player: PlayerId) {
    use vizier_magic_wire::state::PhaseKind;
    let turn = game.state().active_flow_context().unwrap().flow().turn.turn;
    for _ in 0..100 {
        let flow = game.state().active_flow_context().unwrap();
        let current = &flow.flow().turn;
        if current.turn > turn
            && current.player.active() == Some(player)
            && current.phase == PhaseKind::PrecombatMain
            && current.step.is_none()
        {
            return;
        }
        let active = current.player.active().unwrap();
        let result = if current.step == Some(StepKind::DeclareAttackers)
            && flow.flow().priority == PriorityState::Unavailable
        {
            issued(
                game,
                id,
                active,
                &MagicCommand::DeclareAttackers {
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
            matches!(result, MagicOutcome::Committed(_)),
            "turn advance: {result:?}"
        );
    }
    panic!("next main phase not reached")
}

#[test]
fn printed_bitterblade_duration_and_untap_expire_across_recipient_roots() {
    let (mut game, mut id) = fixture();
    declare(&mut game, &mut id);
    choose(&mut game, true);
    resolve(&mut game, true);
    // `choose` completes the suspended declaration with its own command ID.
    // Resume with a fresh ID rather than replaying the declaration's ID.
    id = 6000;
    for _ in 0..8 {
        let flow = game.state().active_flow_context().unwrap();
        if flow.flow().turn.step == Some(StepKind::DeclareBlockers)
            && flow.flow().priority == PriorityState::Unavailable
        {
            break;
        }
        let outcome = pass(&mut game, &mut id);
        assert!(
            matches!(outcome, MagicOutcome::Committed(_)),
            "advance to no blocks: {outcome:?}"
        );
    }
    let result = issued(
        &mut game,
        &mut id,
        B,
        &MagicCommand::DeclareBlockers { blocks: vec![] },
    );
    assert!(
        matches!(result, MagicOutcome::Committed(_)),
        "no blocks: {result:?}"
    );
    for viewer in [A, B] {
        let mut first = root(&game, viewer).expect("exerted combat root");
        let mut branch_id = 7000 + u64::from(viewer.0) * 100;
        advance_to_next_main(&mut first, &mut branch_id, A);
        assert_eq!(
            stats(&first),
            (2, 2, false, true),
            "bonus expires; next untap is skipped"
        );
        for recipient in [A, B] {
            let mut second = root(&first, recipient).expect("skipped untap root");
            assert_eq!(stats(&second), (2, 2, false, true));
            advance_to_next_main(&mut second, &mut branch_id, A);
            assert_eq!(
                stats(&second),
                (2, 2, false, false),
                "following untap is ordinary"
            );
            for final_viewer in [A, B] {
                let restored = root(&second, final_viewer).expect("expired exert root");
                assert_eq!(stats(&restored), (2, 2, false, false));
            }
        }
    }
}

//! Printed loyalty abilities and private decisions across serialized recipient roots.
#![forbid(clippy::wildcard_enum_match_arm)]

use crate::common::{
    finish_payment, issued, pass, region, submit, view_roundtrip_and_root, wire_pack,
};
use crate::knight::{object_in, resolve, root, tap_mana};
use vizier_core::{MatchId, PlayerId};
use vizier_magic_wire::state::{PhaseKind, PriorityState, StepKind, ZoneKind};
use vizier_magic_wire::{
    AbilityActivation, MagicCommand, MagicEngine, MagicOutcome, PuzzleCard, PuzzleSetup,
    SimulationError, Target, ViewerProjection,
};

const A: PlayerId = PlayerId(1);
const B: PlayerId = PlayerId(2);
const SCIONS: &str = "4ecde8d1-e4ec-4bd9-8a80-49885b032557";
const BEAR: &str = "14c8f55d-d177-4c25-a931-ebeb9e6062a0";
const PLAINS: &str = "bc71ebf6-2056-41f7-be35-b2e5c34afa99";
const FOREST: &str = "b34bb2dc-c1af-4d77-b0b3-a0fb342a5fc6";
const ISLAND: &str = "b2c6aa39-2d2a-459c-a555-fb48ba993373";
const MOUNTAIN: &str = "a3fb7228-e76b-4e96-a40e-20b5fed75685";
const SOURCE: &str = include_str!("royal_scions_sources.jsonl");

fn fixture() -> (MagicEngine, u64) {
    let pack = wire_pack(SOURCE);
    let mut rows = vec![
        (SCIONS, A, ZoneKind::Hand),
        (PLAINS, A, ZoneKind::Hand),
        (ISLAND, A, ZoneKind::Battlefield),
        (MOUNTAIN, A, ZoneKind::Battlefield),
        (PLAINS, A, ZoneKind::Battlefield),
        (BEAR, A, ZoneKind::Battlefield),
    ];
    for player in [A, B] {
        rows.extend(std::iter::repeat_n((FOREST, player, ZoneKind::Library), 8));
    }
    let cards = rows
        .into_iter()
        .map(|(oracle, owner, zone)| PuzzleCard {
            definition: pack.id_for_oracle(oracle).expect("printed card"),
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
    tap_mana(&mut game, &mut id, A, ISLAND, 1);
    tap_mana(&mut game, &mut id, A, MOUNTAIN, 1);
    tap_mana(&mut game, &mut id, A, PLAINS, 1);
    let source = object_in(&game, Some(A), ZoneKind::Hand, SCIONS);
    let result = submit(
        &mut game,
        &mut id,
        A,
        MagicCommand::CastSpell { object: source },
    );
    finish_payment(&mut game, &mut id, result);
    resolve(&mut game, &mut id);
    (game, id)
}

fn paired(game: &MagicEngine, stage: &str) {
    for viewer in [A, B] {
        view_roundtrip_and_root(game, viewer, "royal-scions", stage);
    }
}

fn activate(game: &mut MagicEngine, id: &mut u64, ordinal: u32) -> MagicOutcome {
    let source = object_in(game, None, ZoneKind::Battlefield, SCIONS);
    submit(
        game,
        id,
        A,
        MagicCommand::ActivateAbility {
            activation: AbilityActivation {
                source,
                ability_ordinal: ordinal,
            },
        },
    )
}

fn discard(game: &MagicEngine) -> MagicCommand {
    let plains = object_in(game, Some(A), ZoneKind::Hand, PLAINS);
    if let Some(choice) = game.pending_object_choice_decision() {
        assert_eq!(choice.player, A);
        assert!(choice.candidates.contains(&plains));
        MagicCommand::ChooseObject {
            decision_id: choice.id,
            decision_revision: choice.expected_revision,
            object: plains,
        }
    } else {
        let choice = game
            .pending_object_group_decision()
            .expect("discard decision");
        assert_eq!(choice.player, A);
        assert!(choice.candidates.contains(&plains));
        MagicCommand::ChooseObjectGroup {
            decision_id: choice.id,
            decision_revision: choice.expected_revision,
            objects: vec![plains],
        }
    }
}

fn finish_discard(game: &mut MagicEngine, expected_hand: usize) {
    let command = discard(game);
    game.player_view_action_for_command(&mut ViewerProjection::for_player_view(A, 7), A, &command)
        .expect("owner may bind discard");
    assert!(
        game.player_view_action_for_command(
            &mut ViewerProjection::for_player_view(B, 7),
            B,
            &command,
        )
        .is_err()
    );
    let mut id = game.pending_command_id().unwrap().0;
    assert!(matches!(
        issued(game, &mut id, A, &command),
        MagicOutcome::Committed(_)
    ));
    object_in(game, Some(A), ZoneKind::Graveyard, PLAINS);
    assert_eq!(region(game, A, ZoneKind::Hand).len(), expected_hand);
    paired(game, "discard completed");
}

#[test]
fn royal_scions_printed_draw_discard_reconstructs_private_continuation() {
    let (mut game, mut id) = fixture();
    paired(&game, "initial");
    for viewer in [A, B] {
        root(&game, viewer).expect("initial independent recipient root");
    }
    let hand_before = region(&game, A, ZoneKind::Hand).len();
    assert!(matches!(
        activate(&mut game, &mut id, 0),
        MagicOutcome::Committed(_)
    ));
    paired(&game, "loyalty on stack");
    for _ in 0..4 {
        if game.pending_object_choice_decision().is_some()
            || game.pending_object_group_decision().is_some()
        {
            break;
        }
        let result = pass(&mut game, &mut id);
        assert!(matches!(
            result,
            MagicOutcome::Committed(_)
                | MagicOutcome::SuspendedObjectChoice(_)
                | MagicOutcome::SuspendedObjectGroup(_)
        ));
    }
    assert_eq!(
        region(&game, A, ZoneKind::Hand).len(),
        hand_before + 1,
        "draw precedes discard"
    );
    paired(&game, "private discard");
    assert!(matches!(
        root(&game, B),
        Err(SimulationError::IncompleteKnowledge)
    ));
    let mut independent = root(&game, A).expect("discard owner root");
    finish_discard(&mut independent, hand_before);
    assert_eq!(
        region(&game, A, ZoneKind::Hand).len(),
        hand_before + 1,
        "branch leaves live game unchanged"
    );
    finish_discard(&mut game, hand_before);
}

#[test]
fn royal_scions_printed_pump_targets_and_rejects_second_activation() {
    let (mut game, mut id) = fixture();
    paired(&game, "initial pump");
    let result = activate(&mut game, &mut id, 1);
    assert!(
        matches!(result, MagicOutcome::Suspended(_)),
        "target choice: {result:?}"
    );
    paired(&game, "pump target");
    let mut branch = root(&game, A).expect("targeting root");
    let bear = object_in(&branch, None, ZoneKind::Battlefield, BEAR);
    let decision = branch.pending_target_decision().expect("target choice");
    let command = decision
        .choose_single(Target::Object(bear))
        .expect("creature target");
    branch
        .player_view_action_for_command(&mut ViewerProjection::for_player_view(A, 7), A, &command)
        .expect("issued target binding");
    let mut branch_id = branch.pending_command_id().unwrap().0;
    let result = issued(&mut branch, &mut branch_id, A, &command);
    finish_payment(&mut branch, &mut branch_id, result);
    resolve(&mut branch, &mut branch_id);
    assert_eq!(
        branch
            .current_characteristics(bear)
            .unwrap()
            .power
            .unwrap()
            .get(),
        4
    );
    paired(&branch, "pump completed");
    assert!(matches!(
        activate(&mut branch, &mut branch_id, 0),
        MagicOutcome::Rejected(_)
    ));
    let live_bear = object_in(&game, None, ZoneKind::Battlefield, BEAR);
    assert_eq!(
        game.current_characteristics(live_bear)
            .unwrap()
            .power
            .unwrap()
            .get(),
        2
    );
}

fn pump(game: &mut MagicEngine, id: &mut u64) {
    let result = activate(game, id, 1);
    let MagicOutcome::Suspended(choice) = result else {
        panic!("loyalty target: {result:?}");
    };
    let bear = object_in(game, None, ZoneKind::Battlefield, BEAR);
    let command = choice.choose_single(Target::Object(bear)).unwrap();
    let result = submit(game, id, A, command);
    finish_payment(game, id, result);
    resolve(game, id);
}

fn next_a_main(game: &mut MagicEngine, id: &mut u64) {
    let mut seen_b = false;
    for _ in 0..100 {
        let flow = game.state().active_flow_context().unwrap().flow();
        let active = flow.turn.player.active().unwrap();
        if active == B {
            seen_b = true;
        }
        if seen_b
            && active == A
            && flow.turn.phase == PhaseKind::PrecombatMain
            && flow.turn.step.is_none()
        {
            return;
        }
        if flow.turn.step == Some(StepKind::DeclareAttackers)
            && flow.priority == PriorityState::Unavailable
        {
            let result = submit(
                game,
                id,
                active,
                MagicCommand::DeclareAttackers {
                    attackers: Vec::new(),
                    defender: if active == A { B } else { A },
                    bands: Vec::new(),
                    attacker_defenders: Vec::new(),
                },
            );
            assert!(
                matches!(result, MagicOutcome::Committed(_)),
                "empty attack: {result:?}"
            );
        } else {
            assert!(matches!(pass(game, id), MagicOutcome::Committed(_)));
        }
    }
    panic!("next main phase not reached");
}

#[test]
fn royal_scions_printed_ultimate_draws_then_targets_from_recipient_root() {
    let (mut game, mut id) = fixture();
    for _ in 0..3 {
        pump(&mut game, &mut id);
        next_a_main(&mut game, &mut id);
    }
    paired(&game, "ultimate available");
    let before = region(&game, A, ZoneKind::Hand).len();
    let result = activate(&mut game, &mut id, 2);
    assert!(
        matches!(result, MagicOutcome::Committed(_)),
        "ultimate: {result:?}"
    );
    paired(&game, "ultimate on stack");
    for _ in 0..5 {
        if game.pending_target_decision().is_some() {
            break;
        }
        let result = pass(&mut game, &mut id);
        assert!(
            matches!(
                result,
                MagicOutcome::Committed(_) | MagicOutcome::Suspended(_)
            ),
            "ultimate resolution: {result:?}"
        );
    }
    assert_eq!(region(&game, A, ZoneKind::Hand).len(), before + 4);
    paired(&game, "reflexive target");
    let mut branch = root(&game, A).expect("trigger controller root");
    let choice = branch
        .pending_target_decision()
        .expect("reflexive target choice");
    let command = choice
        .choose_single(Target::Player(B))
        .expect("opponent is a legal target");
    branch
        .player_view_action_for_command(&mut ViewerProjection::for_player_view(A, 7), A, &command)
        .expect("trigger target binding");
    let mut branch_id = branch.pending_command_id().unwrap().0;
    let result = issued(&mut branch, &mut branch_id, A, &command);
    finish_payment(&mut branch, &mut branch_id, result);
    resolve(&mut branch, &mut branch_id);
    assert_eq!(
        branch.state().root_instance().players[&B].life.get(),
        20 - i64::try_from(before + 4).unwrap()
    );
    assert_eq!(game.state().root_instance().players[&B].life.get(), 20);
    paired(&branch, "ultimate resolved");
}

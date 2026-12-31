//! Mesmeric Sliver's granted optional entry trigger across recipient roots.
use crate::common::{issued, issued_payment, pass, region, view_roundtrip_and_root, wire_pack};
use crate::knight::{object_in, root, root_with_graph, tap_mana};
use vizier_core::{ClientCommandId, MatchId, PlayerId};
use vizier_magic_wire::state::{DecisionValue, PhaseKind, ZoneKind};
use vizier_magic_wire::{MagicCommand, MagicEngine, MagicOutcome, PuzzleCard, PuzzleSetup};

const SOURCE: &str = include_str!("mesmeric_sliver.jsonl");
const A: PlayerId = PlayerId(1);
const B: PlayerId = PlayerId(2);
const SLIVER: &str = "21c82044-6e16-4e41-a6d0-e4d7cb42f37c";
const PLATED: &str = "89d9641c-84a4-41df-af1f-5b552305e895";
const PLAINS: &str = "bc71ebf6-2056-41f7-be35-b2e5c34afa99";
const ISLAND: &str = "b2c6aa39-2d2a-459c-a555-fb48ba993373";
const MOUNTAIN: &str = "a3fb7228-e76b-4e96-a40e-20b5fed75685";
const BEAR: &str = "14c8f55d-d177-4c25-a931-ebeb9e6062a0";

fn other(player: PlayerId) -> PlayerId {
    if player == A { B } else { A }
}

fn pending(controller: PlayerId, other_sliver: bool, opponent_size: Option<usize>) -> MagicEngine {
    let pack = wire_pack(SOURCE);
    let (spell_oracle, land, count) = if other_sliver {
        (PLATED, PLAINS, 1)
    } else {
        (SLIVER, ISLAND, 4)
    };
    let mut rows = vec![(spell_oracle, controller, ZoneKind::Hand)];
    if other_sliver {
        rows.push((SLIVER, other(controller), ZoneKind::Battlefield));
    }
    rows.extend(std::iter::repeat_n(
        (land, controller, ZoneKind::Battlefield),
        count,
    ));
    for player in [A, B] {
        if player == other(controller)
            && let Some(size) = opponent_size
        {
            rows.extend(std::iter::repeat_n(
                (MOUNTAIN, player, ZoneKind::Library),
                size,
            ));
        } else {
            rows.extend(std::iter::repeat_n((ISLAND, player, ZoneKind::Library), 8));
            rows.push((BEAR, player, ZoneKind::Library));
            rows.push((MOUNTAIN, player, ZoneKind::Library));
        }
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
        MatchId([74; 16]),
        [74; 32],
        pack,
        &PuzzleSetup {
            life: [20, 20],
            cards,
        },
    )
    .unwrap();
    let mut id = 1;
    for _ in 0..80 {
        let view = game.project(controller);
        if view.turn.active_player == Some(controller)
            && view.turn.phase == PhaseKind::PrecombatMain
        {
            break;
        }
        if game.pending_value_decision().is_some() {
            // The original grant source also triggers when installed.
            assert!(other_sliver);
            assert!(matches!(
                optional(&mut game, other(controller), false),
                MagicOutcome::Committed(_)
            ));
            id += 1;
            continue;
        }
        let outcome = crate::common::advance_quietly(&mut game, &mut id);
        assert!(
            matches!(
                outcome,
                MagicOutcome::Committed(_) | MagicOutcome::SuspendedValueChoice(_)
            ),
            "turn: {outcome:?}"
        );
    }
    let view = game.project(controller);
    assert_eq!(view.turn.active_player, Some(controller));
    assert_eq!(view.turn.phase, PhaseKind::PrecombatMain);
    tap_mana(&mut game, &mut id, controller, land, count);
    views(&game, "before casting");
    let mut game = root(&game, controller).expect("controller root before casting");
    let spell = object_in(&game, Some(controller), ZoneKind::Hand, spell_oracle);
    let outcome = issued(
        &mut game,
        &mut id,
        controller,
        &MagicCommand::CastSpell { object: spell },
    );
    match outcome {
        MagicOutcome::Committed(_) => {}
        MagicOutcome::SuspendedPayment(payment) => {
            let pending = game.pending_command_id().unwrap();
            assert!(matches!(
                issued_payment(&mut game, &payment, ClientCommandId(pending.0)),
                MagicOutcome::Committed(_)
            ));
            id = pending.0 + 1;
        }
        outcome => panic!("cast: {outcome:?}"),
    }
    for _ in 0..8 {
        if game.pending_value_decision().is_some()
            || game.pending_object_choice_decision().is_some()
        {
            return game;
        }
        let result = pass(&mut game, &mut id);
        assert!(
            !matches!(result, MagicOutcome::Rejected(_)),
            "entry resolution: {result:?}"
        );
    }
    panic!("self-entry optional trigger was not offered")
}

fn answer(game: &mut MagicEngine, controller: PlayerId, value: DecisionValue) -> MagicOutcome {
    let decision = game.pending_value_decision().expect("value choice");
    assert_eq!(
        (decision.player, decision.authority),
        (controller, controller)
    );
    assert!(decision.candidates.contains(&value));
    let command = MagicCommand::ChooseValue {
        decision_id: decision.id,
        decision_revision: decision.expected_revision,
        value,
    };
    let mut id = game.pending_command_id().unwrap().0;
    issued(game, &mut id, controller, &command)
}

fn optional(game: &mut MagicEngine, controller: PlayerId, accept: bool) -> MagicOutcome {
    if game.pending_value_decision().is_some() {
        return answer(game, controller, DecisionValue::Bool(accept));
    }
    let decision = game
        .pending_object_choice_decision()
        .expect("optional choice");
    assert_eq!(
        (decision.player, decision.authority),
        (controller, controller)
    );
    let command = if accept {
        decision.choose(decision.candidates[0]).expect("accept")
    } else {
        decision.cancel()
    };
    let mut id = game.pending_command_id().unwrap().0;
    issued(game, &mut id, controller, &command)
}

fn views(game: &MagicEngine, where_: &'static str) {
    for viewer in [A, B] {
        view_roundtrip_and_root(game, viewer, "Mesmeric Sliver", where_);
    }
}

#[test]
fn printed_mesmeric_sliver_fateseal_continues_from_each_controller_root() {
    for controller in [A, B] {
        let game = pending(controller, false, None);
        views(&game, "optional self-entry trigger");
        let mut declined = root(&game, controller).expect("controller optional root");
        assert!(matches!(
            optional(&mut declined, controller, false),
            MagicOutcome::Committed(_)
        ));
        views(&declined, "declined trigger");
        let mut accepted = root(&game, controller).expect("controller optional root");
        let outcome = optional(&mut accepted, controller, true);
        assert!(
            !matches!(outcome, MagicOutcome::Rejected(_)),
            "accept: {outcome:?}"
        );
        views(&accepted, "opponent choice");
        let mut chosen = root(&accepted, controller).expect("controller opponent-choice root");
        let outcome = answer(
            &mut chosen,
            controller,
            DecisionValue::Player(other(controller)),
        );
        assert!(
            !matches!(outcome, MagicOutcome::Rejected(_)),
            "opponent: {outcome:?}"
        );
        views(&chosen, "private library choice");
        let actor = root_with_graph(&chosen, controller, |graph| {
            assert_eq!(
                graph
                    .pending_object_group
                    .as_ref()
                    .expect("actor group")
                    .candidates
                    .len(),
                1
            );
        });
        actor.expect("actor's serialized private view");
        match root_with_graph(&chosen, other(controller), |graph| {
            assert!(
                graph
                    .pending_object_group
                    .as_ref()
                    .is_none_or(|choice| choice.candidates.is_empty()),
                "opponent must not receive private candidates"
            );
        }) {
            Ok(observer) => assert!(
                observer.pending_object_group_decision().is_none(),
                "opponent must not receive the private choice"
            ),
            Err(vizier_magic_wire::SimulationError::IncompleteKnowledge) => {}
            Err(error) => panic!("observer root: {error:?}"),
        }
        for bottom in [false, true] {
            let mut copy = root(&chosen, controller).expect("controller library-choice root");
            let before = region(&copy, other(controller), ZoneKind::Library);
            let choice = copy
                .pending_object_group_decision()
                .expect("ordered library subset");
            assert_eq!((choice.player, choice.authority), (controller, controller));
            assert!(choice.ordered);
            assert_eq!(
                (choice.minimum, choice.maximum, choice.candidates.len()),
                (0, 1, 1)
            );
            let objects = if bottom {
                vec![choice.candidates[0]]
            } else {
                vec![]
            };
            let command = MagicCommand::ChooseObjectGroup {
                decision_id: choice.id,
                decision_revision: choice.expected_revision,
                objects,
            };
            let mut id = copy.pending_command_id().unwrap().0;
            assert!(matches!(
                issued(&mut copy, &mut id, controller, &command),
                MagicOutcome::Committed(_)
            ));
            let after = region(&copy, other(controller), ZoneKind::Library);
            if bottom {
                assert_ne!(before, after);
            } else {
                assert_eq!(before, after);
            }
            views(&copy, "completed trigger");
        }
    }
}

#[test]
fn printed_mesmeric_sliver_grants_opponents_sliver_its_controller_choice() {
    let game = pending(B, true, None);
    views(&game, "opponent Sliver entry");
    let mut branch = root(&game, B).expect("opponent controller root");
    assert!(matches!(
        optional(&mut branch, B, false),
        MagicOutcome::Committed(_)
    ));
    views(&branch, "opponent declines");
}

#[test]
fn printed_mesmeric_sliver_empty_and_one_card_libraries_in_recipient_roots() {
    for size in [0, 1] {
        let game = pending(A, false, Some(size));
        views(&game, "short library optional entry");
        let mut branch = root(&game, A).expect("controller root");
        let accepted = optional(&mut branch, A, true);
        assert!(!matches!(accepted, MagicOutcome::Rejected(_)));
        views(&branch, "short library opponent choice");
        let mut branch = root(&branch, A).expect("opponent choice root");
        let result = answer(&mut branch, A, DecisionValue::Player(B));
        assert!(!matches!(result, MagicOutcome::Rejected(_)));
        if size == 1 {
            views(&branch, "one-card private choice");
            let mut branch = root(&branch, A).expect("one-card root");
            let choice = branch
                .pending_object_group_decision()
                .expect("one-card ordered subset");
            assert_eq!(
                (choice.minimum, choice.maximum, choice.candidates.len()),
                (0, 1, 1)
            );
            let command = MagicCommand::ChooseObjectGroup {
                decision_id: choice.id,
                decision_revision: choice.expected_revision,
                objects: vec![choice.candidates[0]],
            };
            let mut id = branch.pending_command_id().unwrap().0;
            assert!(matches!(
                issued(&mut branch, &mut id, A, &command),
                MagicOutcome::Committed(_)
            ));
            assert_eq!(region(&branch, B, ZoneKind::Library).len(), 1);
            views(&branch, "one-card completion");
        } else {
            assert!(matches!(result, MagicOutcome::Committed(_)));
            assert_eq!(region(&branch, B, ZoneKind::Library).len(), 0);
            views(&branch, "empty-library completion");
        }
    }
}

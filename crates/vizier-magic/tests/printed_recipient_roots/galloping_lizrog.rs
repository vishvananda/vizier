//! Galloping Lizrog's optional distributed counter payment at recipient boundaries.
use crate::common::{finish_payment, issued, pass, submit, view_roundtrip_and_root, wire_pack};
use crate::knight::{object_in, resolve, root, tap_mana};
use vizier_core::{ActorId, ClientCommandId, MatchId, PlayerId, StateRevision};
use vizier_magic_wire::state::{DecisionValue, PhaseKind, ZoneKind};
use vizier_magic_wire::{
    MagicCommand, MagicEngine, MagicOutcome, PuzzleCard, PuzzleSetup, ViewerProjection,
};

const A: PlayerId = PlayerId(1);
const B: PlayerId = PlayerId(2);
const LIZROG: &str = "3561cd52-961f-4098-9287-58ee43970f0f";
const BEAR: &str = "14c8f55d-d177-4c25-a931-ebeb9e6062a0";
const GIANT: &str = "342199e0-15b6-4824-83da-25caef2592b3";
const BEETLE: &str = "3f79603a-3173-404e-8c69-b2254c1270dc";
const ISLAND: &str = "b2c6aa39-2d2a-459c-a555-fb48ba993373";
const FOREST: &str = "b34bb2dc-c1af-4d77-b0b3-a0fb342a5fc6";

fn fixture() -> (MagicEngine, u64) {
    let pack = wire_pack(include_str!("galloping_lizrog_sources.jsonl"));
    let mut rows = vec![
        (LIZROG, A, ZoneKind::Hand, 0),
        (BEAR, A, ZoneKind::Battlefield, 2),
        (GIANT, A, ZoneKind::Battlefield, 3),
        (BEETLE, B, ZoneKind::Battlefield, 4),
        (FOREST, A, ZoneKind::Battlefield, 5),
    ];
    rows.extend(std::iter::repeat_n(
        (FOREST, A, ZoneKind::Battlefield, 0),
        2,
    ));
    rows.extend(std::iter::repeat_n(
        (ISLAND, A, ZoneKind::Battlefield, 0),
        2,
    ));
    for player in [A, B] {
        rows.extend(std::iter::repeat_n(
            (FOREST, player, ZoneKind::Library, 0),
            4,
        ));
    }
    let cards = rows
        .into_iter()
        .map(|(oracle, owner, zone, plus_one_counters)| PuzzleCard {
            definition: pack.id_for_oracle(oracle).expect("printed definition"),
            owner,
            zone,
            tapped: false,
            plus_one_counters,
            attached_to: None,
        })
        .collect();
    let mut game = MagicEngine::new_puzzle(
        MatchId([141; 16]),
        [141; 32],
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

fn power(game: &MagicEngine, oracle: &str) -> i64 {
    let id = object_in(game, None, ZoneKind::Battlefield, oracle);
    game.current_characteristics(id)
        .unwrap()
        .power
        .unwrap()
        .get()
}

fn forest_counter_total(game: &MagicEngine) -> i64 {
    let definition = game.card_pack().id_for_oracle(FOREST).unwrap();
    let flow = game.state().active_flow_context().unwrap();
    let battlefield = flow
        .objects_in(flow.location(ZoneKind::Battlefield, None).unwrap())
        .unwrap();
    flow.objects()
        .filter(|(id, object)| {
            battlefield.contains(id)
                && object
                    .representation
                    .card_like()
                    .and_then(vizier_magic_wire::state::CardLikeRepresentation::card_definition)
                    == Some(definition)
        })
        .flat_map(|(_, object)| object.counters.values().map(|count| count.get()))
        .sum()
}

fn check_boundaries(game: &MagicEngine, stage: &str) {
    for viewer in [A, B] {
        view_roundtrip_and_root(game, viewer, "galloping_lizrog", stage);
    }
}

fn answer(game: &mut MagicEngine, value: DecisionValue) -> MagicOutcome {
    let choice = game
        .pending_value_decision()
        .expect("resolution value choice");
    assert_eq!(choice.player, A);
    assert_eq!(choice.authority, A);
    assert!(choice.candidates.contains(&value));
    let command = MagicCommand::ChooseValue {
        decision_id: choice.id,
        decision_revision: choice.expected_revision,
        value,
    };
    let fence = game.player_view_fence();
    let mut projection = ViewerProjection::for_player_view(A, 7);
    let action = game
        .player_view_action_for_command(&mut projection, A, &command)
        .expect("issued value");
    let action = vizier_magic_wire::decode_recipient_action(
        &vizier_magic_wire::encode_recipient_action(&action),
    )
    .unwrap();
    let id = game.pending_command_id().unwrap();
    assert!(
        game.player_view_dispatch_at(
            &fence,
            &mut ViewerProjection::for_player_view(B, 7),
            &action,
            ActorId(102),
            id
        )
        .is_err()
    );
    let (meta, bound) = game
        .player_view_dispatch_at(&fence, &mut projection, &action, ActorId(101), id)
        .unwrap();
    assert_eq!(bound, command);
    let outcome = game.submit(meta, bound);
    let before = game.state().clone();
    assert!(game.player_view_fence() != fence);
    assert!(
        game.player_view_dispatch_at(
            &fence,
            &mut projection,
            &action,
            ActorId(101),
            ClientCommandId(id.0 + 10000)
        )
        .is_err()
    );
    assert_eq!(game.state(), &before);
    outcome
}

fn reject_forged(game: &MagicEngine) {
    let choice = game.pending_value_decision().unwrap();
    let value = choice.candidates[0];
    for (player, revision, answer) in [
        (B, choice.expected_revision, value),
        (A, StateRevision(choice.expected_revision.0 + 1), value),
        (
            A,
            choice.expected_revision,
            DecisionValue::VoteOption(u16::MAX),
        ),
    ] {
        let command = MagicCommand::ChooseValue {
            decision_id: choice.id,
            decision_revision: revision,
            value: answer,
        };
        let mut copy = game.clone();
        let before = copy.state().clone();
        let mut id = copy.pending_command_id().unwrap().0;
        assert!(matches!(
            submit(&mut copy, &mut id, player, command),
            MagicOutcome::Rejected(_)
        ));
        assert_eq!(copy.state(), &before);
    }
}

fn entry(viewer: PlayerId) -> MagicEngine {
    let (mut game, mut id) = fixture();
    check_boundaries(&game, "before cast");
    tap_mana(&mut game, &mut id, A, FOREST, 3);
    tap_mana(&mut game, &mut id, A, ISLAND, 2);
    let spell = object_in(&game, Some(A), ZoneKind::Hand, LIZROG);
    let outcome = issued(
        &mut game,
        &mut id,
        A,
        &MagicCommand::CastSpell { object: spell },
    );
    finish_payment(&mut game, &mut id, outcome);
    check_boundaries(&game, "creature spell on stack");
    resolve(&mut game, &mut id);
    object_in(&game, None, ZoneKind::Battlefield, LIZROG);
    check_boundaries(&game, "entry trigger on stack");
    for viewer in [A, B] {
        let copy = root(&game, viewer).expect("entry trigger independent root");
        assert_eq!(
            (
                power(&copy, LIZROG),
                power(&copy, BEAR),
                power(&copy, GIANT),
                power(&copy, BEETLE)
            ),
            (3, 4, 6, 5)
        );
    }
    game = root(&game, viewer).expect("independent entry trigger root");
    id = 3000 + u64::from(viewer.0) * 100;
    for _ in 0..4 {
        if game.pending_value_decision().is_some() {
            return game;
        }
        let outcome = pass(&mut game, &mut id);
        assert!(
            matches!(
                outcome,
                MagicOutcome::Committed(_) | MagicOutcome::SuspendedValueChoice(_)
            ),
            "entry resolution: {outcome:?}"
        );
    }
    panic!("entry trigger did not offer the resolution payment")
}

fn play(mut game: MagicEngine, selection: [u16; 2], decline: bool) -> MagicEngine {
    let mut seen = Vec::new();
    for _ in 0..3 {
        let Some(choice) = game.pending_value_decision() else {
            break;
        };
        check_boundaries(&game, "payment choice");
        reject_forged(&game);
        let mut chooser = root(&game, A).expect("chooser independent root");
        let restored = chooser.pending_value_decision().expect("restored choice");
        assert_eq!(restored.candidates, choice.candidates);
        let value = if restored.candidates.contains(&DecisionValue::Bool(true)) {
            DecisionValue::Bool(!decline)
        } else {
            assert!(!decline, "decline branch requires separate Boolean");
            let max = restored
                .candidates
                .iter()
                .filter_map(|value| match value {
                    DecisionValue::VoteOption(n) => Some(*n),
                    _ => None,
                })
                .max()
                .expect("numeric counter choice");
            assert!(
                max == 2 || max == 3,
                "only two controlled creature holders are eligible: {max}"
            );
            let expected: Vec<_> = (0..=max).map(DecisionValue::VoteOption).collect();
            assert_eq!(restored.candidates.len(), expected.len());
            assert!(
                expected
                    .iter()
                    .all(|value| restored.candidates.contains(value))
            );
            assert!(!seen.contains(&max), "a holder is presented only once");
            seen.push(max);
            let index = usize::from(max != 2);
            DecisionValue::VoteOption(selection[index])
        };
        let outcome = answer(&mut chooser, value);
        assert!(
            matches!(
                outcome,
                MagicOutcome::Committed(_) | MagicOutcome::SuspendedValueChoice(_)
            ),
            "payment: {outcome:?}"
        );
        game = chooser;
    }
    assert!(
        game.pending_value_decision().is_none(),
        "unexpected extra holder"
    );
    if !decline {
        seen.sort_unstable();
        assert_eq!(seen, [2, 3]);
    }
    game
}

#[test]
fn galloping_lizrog_recipient_roots_distributed_counter_payment() {
    for viewer in [A, B] {
        let pending = entry(viewer);
        for (selection, expected) in [
            ([0, 0], [3, 4, 6]),
            ([1, 2], [9, 3, 4]),
            ([2, 3], [13, 2, 3]),
        ] {
            let game = play(
                root(&pending, A).expect("first chooser root"),
                selection,
                false,
            );
            assert_eq!(
                [
                    power(&game, LIZROG),
                    power(&game, BEAR),
                    power(&game, GIANT)
                ],
                expected
            );
            assert_eq!(power(&game, BEETLE), 5, "opponent counters are untouched");
            assert_eq!(
                forest_counter_total(&game),
                5,
                "noncreature counters are untouched"
            );
            check_boundaries(&game, "payment applied");
            for viewer in [A, B] {
                let rebuilt = root(&game, viewer).expect("completed independent root");
                assert_eq!(
                    [
                        power(&rebuilt, LIZROG),
                        power(&rebuilt, BEAR),
                        power(&rebuilt, GIANT)
                    ],
                    expected
                );
                assert_eq!(power(&rebuilt, BEETLE), 5);
                assert_eq!(forest_counter_total(&rebuilt), 5);
            }
        }
    }
}

#[test]
fn galloping_lizrog_optional_decline_preserves_all_counters() {
    let pending = entry(A);
    if !pending
        .pending_value_decision()
        .unwrap()
        .candidates
        .contains(&DecisionValue::Bool(false))
    {
        return;
    }
    let game = play(
        root(&pending, A).expect("decline chooser root"),
        [0, 0],
        true,
    );
    assert_eq!(
        [
            power(&game, LIZROG),
            power(&game, BEAR),
            power(&game, GIANT),
            power(&game, BEETLE)
        ],
        [3, 4, 6, 5]
    );
    assert_eq!(forest_counter_total(&game), 5);
    check_boundaries(&game, "declined");
}

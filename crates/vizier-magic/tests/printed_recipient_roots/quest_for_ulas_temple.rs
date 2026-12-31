use crate::common::{issued, region, view_roundtrip_and_root, wire_pack};
use crate::knight::{object_in, root};
use vizier_core::{Hash256, MatchId, PlayerId};
use vizier_magic_wire::recipient::{CURSOR_SCHEMA, ObservationCursor, Position, StreamScope};
use vizier_magic_wire::state::{DecisionValue, StepKind, ZoneKind};
use vizier_magic_wire::{
    MagicCommand, MagicEngine, MagicOutcome, PuzzleCard, PuzzleSetup, SemanticLocation,
    SemanticRegionHandle, ViewerProjection,
};

const A: PlayerId = PlayerId(1);
const B: PlayerId = PlayerId(2);
const TEMPLE: &str = "434807c5-5948-4181-a46c-2c834d0a2f0b";
const BEAR: &str = "14c8f55d-d177-4c25-a931-ebeb9e6062a0";
const LAND: &str = "b2c6aa39-2d2a-459c-a555-fb48ba993373";
const KRAKEN: &str = "08e6c786-d553-4c23-9137-cfad84146739";
const OCTOPUS: &str = "c181d2a4-5959-4409-9bd3-ecedf8ec9516";

fn fixture(top: &'static str) -> MagicEngine {
    let pack = wire_pack(include_str!("quest_for_ulas_temple.jsonl"));
    let mut rows = vec![
        (TEMPLE, A, ZoneKind::Battlefield),
        (KRAKEN, A, ZoneKind::Hand),
        (OCTOPUS, A, ZoneKind::Hand),
        (BEAR, A, ZoneKind::Hand),
    ];
    rows.extend(std::iter::repeat_n((top, A, ZoneKind::Library), 6));
    rows.extend(std::iter::repeat_n((LAND, B, ZoneKind::Library), 6));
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
    MagicEngine::new_puzzle(
        MatchId([93; 16]),
        [93; 32],
        pack,
        &PuzzleSetup {
            life: [20, 20],
            cards,
        },
    )
    .unwrap()
}

fn views(game: &MagicEngine, stage: &str) {
    for viewer in [A, B] {
        view_roundtrip_and_root(game, viewer, "quest-for-ulas-temple", stage);
    }
}

// The owner can see just the inspected position. The other recipient
// learns that identity only when the reveal actually happens.
fn visible_top(game: &MagicEngine, top: &str, viewers: &[PlayerId]) {
    for viewer in [A, B] {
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
        let library = decoded
            .view()
            .zones
            .iter()
            .find(|zone| zone.kind == ZoneKind::Library && zone.owner == Some(A))
            .unwrap();
        if viewers.contains(&viewer) {
            assert_eq!(library.cards.len(), 1);
            assert_eq!(
                library.cards[0].definition,
                game.card_pack().id_for_oracle(top).unwrap()
            );
        } else {
            assert!(library.cards.is_empty());
        }
    }
}

fn quest_count(game: &MagicEngine) -> i64 {
    let temple = object_in(game, None, ZoneKind::Battlefield, TEMPLE);
    let flow = game.state().active_flow_context().unwrap();
    let (_, state) = flow
        .objects()
        .find(|(object, _)| *object == temple)
        .unwrap();
    state.counters.values().map(|n| n.get()).sum()
}

// Follow normal priority through quiet turns. No combatants are declared.
// Reaching an earlier end-step decision below the threshold fails the test.
fn next_question(game: &mut MagicEngine, id: &mut u64, step: StepKind, active: PlayerId) {
    for _ in 0..96 {
        let context = game.state().active_flow_context().unwrap();
        let flow = context.flow();
        let actor = flow.turn.normal_turn_player;
        if game.pending_value_decision().is_some() {
            assert_eq!(flow.turn.step, Some(step));
            assert_eq!(actor, active);
            views(game, "optional action");
            return;
        }
        let outcome = crate::common::advance_quietly(game, id);
        assert!(matches!(
            outcome,
            MagicOutcome::Committed(_) | MagicOutcome::SuspendedValueChoice(_)
        ));
    }
    panic!("missing optional action")
}

fn answer(game: &mut MagicEngine, id: &mut u64, yes: bool) -> MagicOutcome {
    let question = game.pending_value_decision().unwrap();
    assert_eq!(question.authority, A);
    assert!(question.candidates.contains(&DecisionValue::Bool(yes)));
    *id = game.pending_command_id().unwrap().0;
    issued(
        game,
        id,
        A,
        &MagicCommand::ChooseValue {
            decision_id: question.id,
            decision_revision: question.expected_revision,
            value: DecisionValue::Bool(yes),
        },
    )
}

fn upkeep(game: &mut MagicEngine, id: &mut u64, top: &str, look: bool, reveal: bool) {
    next_question(game, id, StepKind::Upkeep, A);
    visible_top(game, top, &[]);
    let before = region(game, A, ZoneKind::Library);
    let count = quest_count(game);
    let outcome = answer(game, id, look);
    if look && top == BEAR {
        assert!(
            matches!(outcome, MagicOutcome::Committed(_)),
            "reveal: {outcome:?}"
        );
        assert!(game.pending_value_decision().is_some());
        views(game, "private look");
        visible_top(game, top, &[A]);
        assert_eq!(quest_count(game), count);
        assert!(matches!(
            answer(game, id, reveal),
            MagicOutcome::Committed(_)
        ));
    } else {
        assert!(matches!(outcome, MagicOutcome::Committed(_)));
    }
    assert!(game.open_decision().is_none());
    assert_eq!(quest_count(game), count + i64::from(reveal));
    assert_eq!(region(game, A, ZoneKind::Library), before);
    let expected: &[PlayerId] = if reveal {
        &[A, B]
    } else if look {
        &[A]
    } else {
        &[]
    };
    visible_top(game, top, expected);
    views(game, "upkeep resolved");
}

#[test]
fn inspection_privacy_and_independent_elections() {
    for (top, look, reveal) in [
        (BEAR, false, false),
        (BEAR, true, false),
        (BEAR, true, true),
        (LAND, true, false),
    ] {
        let start = fixture(top);
        for viewer in [A, B] {
            let mut game = root(&start, viewer).expect("initial recipient root");
            let mut id = 100;
            upkeep(&mut game, &mut id, top, look, reveal);
        }
    }
}

#[test]
fn third_counter_enables_each_end_step_with_a_private_hand_choice() {
    let mut start = fixture(BEAR);
    let mut id = 100;
    for n in 1..=3 {
        upkeep(&mut start, &mut id, BEAR, true, true);
        assert_eq!(quest_count(&start), n);
    }
    for viewer in [A, B] {
        let mut game = root(&start, viewer).expect("third counter");
        let mut id = 900;
        next_question(&mut game, &mut id, StepKind::End, A);
        assert!(matches!(
            answer(&mut game, &mut id, false),
            MagicOutcome::Committed(_)
        ));
        views(&game, "declined end step");
        next_question(&mut game, &mut id, StepKind::End, B);
        assert!(matches!(
            answer(&mut game, &mut id, true),
            MagicOutcome::SuspendedObjectGroup(_)
        ));
        views(&game, "eligible cards");
        let choice = game.pending_object_group_decision().unwrap();
        assert_eq!(choice.authority, A);
        assert_eq!(choice.candidates.len(), 2);
        let bear = object_in(&game, Some(A), ZoneKind::Hand, BEAR);
        assert!(choice.choose(vec![bear]).is_none());
        let kraken = object_in(&game, Some(A), ZoneKind::Hand, KRAKEN);
        let octopus = object_in(&game, Some(A), ZoneKind::Hand, OCTOPUS);
        assert!(choice.choose(vec![kraken, octopus]).is_none());
        let selected = if viewer == A { kraken } else { octopus };
        let command = choice.choose(vec![selected]).unwrap();
        id = game.pending_command_id().unwrap().0;
        assert!(matches!(
            issued(&mut game, &mut id, A, &command),
            MagicOutcome::Committed(_)
        ));
        views(&game, "hand entry");
        object_in(
            &game,
            None,
            ZoneKind::Battlefield,
            if viewer == A { KRAKEN } else { OCTOPUS },
        );
        object_in(
            &game,
            Some(A),
            ZoneKind::Hand,
            if viewer == A { OCTOPUS } else { KRAKEN },
        );
        assert_eq!(quest_count(&game), 3);
    }
}

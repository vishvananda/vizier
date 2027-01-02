//! An opponent chooses among the cards that a search exiled (rules 608.2d and
//! 701.23a). The cards are face up in exile, so the root of each recipient
//! names them, and only the chosen player holds authority to answer.
use crate::common::{finish_payment, pass, submit, view_roundtrip_and_root, wire_pack};
use crate::knight::{object_in, root, tap_mana};
use vizier_core::{Hash256, MatchId, ObjectId, PlayerId};
use vizier_magic_wire::recipient::{CURSOR_SCHEMA, ObservationCursor, Position, StreamScope};
use vizier_magic_wire::state::ZoneKind;
use vizier_magic_wire::{
    MagicCommand, MagicEngine, MagicOutcome, PuzzleCard, PuzzleSetup, SemanticLocation,
    SemanticRegionHandle, SimulationError, ViewerProjection,
};

const A: PlayerId = PlayerId(1);
const B: PlayerId = PlayerId(2);
const ULTIMATUM: &str = "0eecdfb3-3b05-4051-a660-060ff6df80ef";
const BEAR: &str = "14c8f55d-d177-4c25-a931-ebeb9e6062a0";
const GIANT: &str = "342199e0-15b6-4824-83da-25caef2592b3";
const SHOCK: &str = "a9d288b8-cdc1-4e55-a0c9-d6edfc95e65d";
const FOREST: &str = "b34bb2dc-c1af-4d77-b0b3-a0fb342a5fc6";
const SWAMP: &str = "56719f6a-1a6c-4c0a-8d21-18f7d7350b68";
const ISLAND: &str = "b2c6aa39-2d2a-459c-a555-fb48ba993373";
const SOURCES: &str = include_str!("searched_choice.jsonl");

fn fixture() -> (MagicEngine, u64) {
    let pack = wire_pack(SOURCES);
    let mut rows = vec![(ULTIMATUM, A, ZoneKind::Hand)];
    rows.extend(std::iter::repeat_n((SWAMP, A, ZoneKind::Battlefield), 2));
    rows.extend(std::iter::repeat_n((FOREST, A, ZoneKind::Battlefield), 3));
    rows.extend(std::iter::repeat_n((ISLAND, A, ZoneKind::Battlefield), 2));
    rows.extend([BEAR, GIANT, SHOCK].map(|card| (card, A, ZoneKind::Library)));
    rows.extend(std::iter::repeat_n((FOREST, A, ZoneKind::Library), 3));
    rows.extend(std::iter::repeat_n((FOREST, B, ZoneKind::Library), 3));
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
        MatchId([92; 16]),
        [92; 32],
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
        turn.phase != vizier_magic_wire::state::PhaseKind::PrecombatMain || turn.step.is_some()
    } {
        assert!(matches!(
            pass(&mut game, &mut id),
            MagicOutcome::Committed(_)
        ));
    }
    (game, id)
}

/// Whether the view of `viewer` holds the candidates of the open question.
fn holds_question(game: &MagicEngine, viewer: PlayerId) -> bool {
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
    let graph = view.recipient().graph();
    assert!(graph.pending);
    graph.pending_object_group.is_some()
}

fn choose_cards(game: &mut MagicEngine, id: &mut u64, cards: &[ObjectId]) -> MagicOutcome {
    let pending = game.pending_object_group_decision().expect("card question");
    let player = pending.authority;
    let command = pending.choose(cards.to_vec()).expect("offered cards");
    *id = game.pending_command_id().expect("command").0;
    submit(game, id, player, command)
}

/// Cast the spell and answer up to the question of the opponent.
fn asked(game: &mut MagicEngine, id: &mut u64) -> [ObjectId; 3] {
    let found = [BEAR, GIANT, SHOCK].map(|card| object_in(game, Some(A), ZoneKind::Library, card));
    tap_mana(game, id, A, SWAMP, 2);
    tap_mana(game, id, A, FOREST, 3);
    tap_mana(game, id, A, ISLAND, 2);
    let spell = object_in(game, Some(A), ZoneKind::Hand, ULTIMATUM);
    let outcome = submit(game, id, A, MagicCommand::CastSpell { object: spell });
    finish_payment(game, id, outcome);
    for _ in 0..2 {
        if game.pending_object_group_decision().is_some() {
            break;
        }
        pass(game, id);
    }
    choose_cards(game, id, &found);
    if let Some(choice) = game.pending_value_decision() {
        *id = game.pending_command_id().expect("command").0;
        let outcome = submit(
            game,
            id,
            A,
            MagicCommand::ChooseValue {
                decision_id: choice.id,
                decision_revision: choice.expected_revision,
                value: choice.candidates[0],
            },
        );
        assert!(!matches!(outcome, MagicOutcome::Rejected(_)), "{outcome:?}");
    }
    found
}

#[test]
fn the_opponent_chooses_among_the_exiled_cards_in_independent_roots() {
    let (mut game, mut id) = fixture();
    asked(&mut game, &mut id);
    let pending = game.pending_object_group_decision().expect("the opponent");
    assert_eq!((pending.authority, pending.candidates.len()), (B, 3));

    for viewer in [A, B] {
        view_roundtrip_and_root(&game, viewer, "searched-choice", "opponent");
        // The exiled cards are face up: each recipient names them.
        let graph = game.project(viewer);
        assert!(!graph.stack.is_empty());
    }
    // The question is published to its authority alone, so the graph of the
    // caster holds a pending decision without its candidates, and no root
    // can rebuild the wait from it.
    assert!(!holds_question(&game, A) && holds_question(&game, B));
    assert!(matches!(
        root(&game, A),
        Err(SimulationError::IncompleteKnowledge)
    ));
    let mut copy = root(&game, B).expect("root of the chooser");
    let exiled = [BEAR, GIANT, SHOCK].map(|card| object_in(&copy, None, ZoneKind::Exile, card));
    let mut next = 1000;
    let outcome = choose_cards(&mut copy, &mut next, &[exiled[2]]);
    assert!(!matches!(outcome, MagicOutcome::Rejected(_)), "{outcome:?}");
    // The chosen card is shuffled back, and the caster may cast the others.
    object_in(&copy, Some(A), ZoneKind::Library, SHOCK);
    object_in(&copy, None, ZoneKind::Exile, BEAR);
}

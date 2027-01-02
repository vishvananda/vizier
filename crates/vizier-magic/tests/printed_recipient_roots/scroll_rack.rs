//! The cards that Scroll Rack exiles face down and orders are the secret of
//! their owner (rules 406.3 and 401.4). The root of the owner holds the
//! order question, and the view of the opponent does not change with the
//! identity of a chosen card.
use crate::common::{finish_payment, submit, view_roundtrip_and_root, wire_pack};
use crate::knight::{object_in, root, tap_mana};
use vizier_core::{Hash256, MatchId, ObjectId, PlayerId};
use vizier_magic_wire::recipient::{CURSOR_SCHEMA, ObservationCursor, Position, StreamScope};
use vizier_magic_wire::state::ZoneKind;
use vizier_magic_wire::{
    AbilityActivation, MagicCommand, MagicEngine, MagicOutcome, PuzzleCard, PuzzleSetup,
    SemanticLocation, SemanticRegionHandle, ViewerProjection,
};

const A: PlayerId = PlayerId(1);
const B: PlayerId = PlayerId(2);
const RACK: &str = "648bd03d-247e-4d6f-87a9-12a67688cbf5";
const BEAR: &str = "14c8f55d-d177-4c25-a931-ebeb9e6062a0";
const GIANT: &str = "342199e0-15b6-4824-83da-25caef2592b3";
const SHOCK: &str = "a9d288b8-cdc1-4e55-a0c9-d6edfc95e65d";
const FOREST: &str = "b34bb2dc-c1af-4d77-b0b3-a0fb342a5fc6";

fn fixture(second: &str) -> (MagicEngine, u64) {
    let pack = wire_pack(include_str!("scroll_rack.jsonl"));
    let mut rows = vec![
        (RACK, A, ZoneKind::Battlefield),
        (FOREST, A, ZoneKind::Battlefield),
        (BEAR, A, ZoneKind::Hand),
        (second, A, ZoneKind::Hand),
    ];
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
        MatchId([93; 16]),
        [93; 32],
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
            crate::common::pass(&mut game, &mut id),
            MagicOutcome::Committed(_)
        ));
    }
    (game, id)
}

fn choose_cards(game: &mut MagicEngine, id: &mut u64, cards: &[ObjectId]) -> MagicOutcome {
    let pending = game.pending_object_group_decision().expect("card question");
    let player = pending.authority;
    let command = pending.choose(cards.to_vec()).expect("offered cards");
    *id = game.pending_command_id().expect("command").0;
    submit(game, id, player, command)
}

/// Activate the Rack and exile both hand cards, up to the order question.
fn asked(game: &mut MagicEngine, id: &mut u64, second: &str) {
    let chosen = [BEAR, second].map(|card| object_in(game, Some(A), ZoneKind::Hand, card));
    tap_mana(game, id, A, FOREST, 1);
    let rack = object_in(game, None, ZoneKind::Battlefield, RACK);
    let outcome = submit(
        game,
        id,
        A,
        MagicCommand::ActivateAbility {
            activation: AbilityActivation {
                source: rack,
                ability_ordinal: 0,
            },
        },
    );
    finish_payment(game, id, outcome);
    for _ in 0..2 {
        if game.pending_object_group_decision().is_some() {
            break;
        }
        crate::common::pass(game, id);
    }
    let outcome = choose_cards(game, id, &chosen);
    assert!(!matches!(outcome, MagicOutcome::Rejected(_)), "{outcome:?}");
}

/// What the view of `viewer` says about the game.
fn seen(game: &MagicEngine, viewer: PlayerId) -> String {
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
    format!("{:?}", view.recipient().graph())
}

#[test]
fn the_owner_alone_learns_the_cards_that_the_rack_exiles() {
    let (mut game, mut id) = fixture(GIANT);
    asked(&mut game, &mut id, GIANT);
    let (mut other, mut other_id) = fixture(SHOCK);
    asked(&mut other, &mut other_id, SHOCK);
    // The opponent sees the same game with either card; the owner does not.
    assert_eq!(seen(&game, B), seen(&other, B));
    assert_ne!(seen(&game, A), seen(&other, A));

    view_roundtrip_and_root(&game, A, "scroll-rack", "order");
    let mut copy = root(&game, A).expect("root of the owner");
    let exiled = [BEAR, GIANT].map(|card| object_in(&copy, None, ZoneKind::Exile, card));
    let mut next = 1000;
    let outcome = choose_cards(&mut copy, &mut next, &[exiled[1], exiled[0]]);
    assert!(!matches!(outcome, MagicOutcome::Rejected(_)), "{outcome:?}");
    for card in [BEAR, GIANT] {
        object_in(&copy, Some(A), ZoneKind::Library, card);
    }
}

//! The controller's receipt is private even when the host was an opponent's.
use super::common::{issued, pass, region, wire_pack};
use super::knight::{cast_target, object_in, resolve, root, root_with_graph, tap_mana};
use vizier_core::{MatchId, PlayerId};
use vizier_magic_wire::state::{Happening, HistoryFactKind, ZoneKind};
use vizier_magic_wire::{
    MagicEngine, MagicOutcome, PuzzleCard, PuzzleSetup, SemanticObjectChoiceOrigin,
    SemanticObjectReference, SemanticReferenceGraph, SimulationError,
};

const A: PlayerId = PlayerId(1);
const B: PlayerId = PlayerId(2);
const AURA: &str = "5a747256-4215-4334-98ab-0c2e4ed92e47";
const HOST: &str = "14c8f55d-d177-4c25-a931-ebeb9e6062a0";
const SHOCK: &str = "a9d288b8-cdc1-4e55-a0c9-d6edfc95e65d";
const MOUNTAIN: &str = "a3fb7228-e76b-4e96-a40e-20b5fed75685";
const OLD: &str = "56719f6a-1a6c-4c0a-8d21-18f7d7350b68";
const FOREST: &str = "b34bb2dc-c1af-4d77-b0b3-a0fb342a5fc6";
const ISLAND: &str = "b2c6aa39-2d2a-459c-a555-fb48ba993373";
const PLAINS: &str = "bc71ebf6-2056-41f7-be35-b2e5c34afa99";
const SPIRIT: &str = "1463795b-ec0c-44d6-ae1a-55f78d9843ec";
const REFLECTION: &str = "692a6833-3014-42f6-b1ad-333bb3292c65";

fn death_trigger(rule: Option<&str>) -> (MagicEngine, u64) {
    use ZoneKind::{Battlefield, Hand, Library};
    let pack = wire_pack(include_str!("casting_of_bones.jsonl"));
    let mut rows = vec![
        (HOST, B, Battlefield),
        (AURA, A, Battlefield),
        (MOUNTAIN, A, Battlefield),
        (SHOCK, A, Hand),
        (OLD, A, Hand),
        (FOREST, A, Library),
        (ISLAND, A, Library),
        (PLAINS, A, Library),
        (FOREST, B, Library),
    ];
    if let Some(rule) = rule {
        rows.push((rule, A, Battlefield));
    }
    if rule == Some(REFLECTION) {
        rows.extend([
            (ISLAND, A, Library),
            (PLAINS, A, Library),
            (FOREST, A, Library),
        ]);
    }
    let cards = rows
        .into_iter()
        .map(|(oracle, owner, zone)| PuzzleCard {
            definition: pack.id_for_oracle(oracle).unwrap(),
            owner,
            zone,
            tapped: false,
            plus_one_counters: 0,
            attached_to: (oracle == AURA).then_some(0),
        })
        .collect();
    let mut game = MagicEngine::new_puzzle(
        MatchId([71; 16]),
        [71; 32],
        pack,
        &PuzzleSetup {
            life: [20, 20],
            cards,
        },
    )
    .unwrap();
    for viewer in [A, B] {
        root(&game, viewer).unwrap();
    }
    let mut id = 1;
    let host = object_in(&game, None, Battlefield, HOST);
    tap_mana(&mut game, &mut id, A, MOUNTAIN, 1);
    cast_target(&mut game, &mut id, A, SHOCK, host);
    resolve(&mut game, &mut id);
    object_in(&game, Some(A), ZoneKind::Graveyard, AURA);
    object_in(&game, Some(B), ZoneKind::Graveyard, HOST);
    assert_eq!(region(&game, A, Hand).len(), 1);
    (game, id)
}

fn choose_at_resolution(game: &mut MagicEngine, id: &mut u64) {
    assert!(matches!(pass(game, id), MagicOutcome::Committed(_)));
    let outcome = pass(game, id);
    assert!(
        matches!(
            outcome,
            MagicOutcome::Committed(_) | MagicOutcome::SuspendedObjectChoice(_)
        ),
        "{outcome:?}"
    );
    assert!(game.pending_object_choice_decision().is_some());
}

fn count_receipts(graph: &SemanticReferenceGraph) -> usize {
    graph
        .rules_history
        .iter()
        .filter(|fact| {
            matches!(
                fact.kind,
                HistoryFactKind::Happened {
                    happening: Happening::RetainedDraw,
                    ..
                }
            )
        })
        .count()
}

fn answer(game: &mut MagicEngine, expected: usize, pick: Option<&str>) {
    let pending = game.pending_object_choice_decision().unwrap();
    assert_eq!((pending.player, pending.authority), (A, A));
    assert_eq!(pending.candidates.len(), expected);
    let old = object_in(game, Some(A), ZoneKind::Hand, OLD);
    assert!(pending.choose(old).is_none());
    for card in &pending.candidates {
        assert!(region(game, A, ZoneKind::Hand).contains(card));
    }
    let selected = pick.map_or(pending.candidates[0], |oracle| {
        object_in(game, Some(A), ZoneKind::Hand, oracle)
    });
    let command = pending.choose(selected).unwrap();
    let mut id = game.pending_command_id().unwrap().0;
    let outcome = issued(game, &mut id, A, &command);
    assert!(matches!(outcome, MagicOutcome::Committed(_)), "{outcome:?}");
    assert!(game.pending_object_choice_decision().is_none());
    for viewer in [A, B] {
        let copy = root_with_graph(game, viewer, |graph| {
            assert!(!graph.pending);
            assert_eq!(
                count_receipts(graph),
                if viewer == A { expected - 1 } else { 0 }
            );
        })
        .unwrap();
        object_in(&copy, Some(A), ZoneKind::Hand, OLD);
        if let Some(oracle) = pick {
            object_in(&copy, Some(A), ZoneKind::Graveyard, oracle);
        }
        assert_eq!(region(&copy, A, ZoneKind::Hand).len(), expected);
        assert_eq!(region(&copy, B, ZoneKind::Library).len(), 1);
        assert_eq!(region(&copy, A, ZoneKind::Library).len(), 3 - expected);
    }
}

#[test]
fn private_draw_receipt_and_discard_survive_independent_roots() {
    let (mut game, mut id) = death_trigger(None);
    // Both public roots can start the trigger. Only A can answer the private wait.
    for (viewer, pick) in [(A, FOREST), (B, PLAINS)] {
        let mut copy = root(&game, viewer).unwrap();
        let mut next_id = 20;
        choose_at_resolution(&mut copy, &mut next_id);
        answer(&mut copy, 3, Some(pick));
    }
    choose_at_resolution(&mut game, &mut id);
    let mut chooser = root_with_graph(&game, A, |graph| {
        assert!(graph.pending);
        assert_eq!(graph.recipient_hand.len(), 4);
        let decision = graph.pending_object_choice.as_ref().unwrap();
        assert_eq!(
            decision.origin,
            SemanticObjectChoiceOrigin::EvaluatedDiscard
        );
        assert_eq!(decision.candidates.len(), 3);
        assert!(decision.inspected.is_empty());
        assert!(decision.chosen.is_empty());
        assert_eq!(count_receipts(graph), 3);
        for handle in &decision.candidates {
            assert!(graph.rules_history.iter().any(|fact| matches!(
                fact.kind,
                HistoryFactKind::Happened {
                    object: SemanticObjectReference::Present(card),
                    happening: Happening::RetainedDraw,
                } if card == *handle
            )));
        }
    })
    .unwrap();
    let wait = root_with_graph(&game, B, |graph| {
        assert!(graph.pending);
        assert_eq!(graph.decision_control.unwrap().authority, A);
        assert!(graph.pending_object_choice.is_none());
        assert!(graph.visible_other_hands.is_empty());
        assert_eq!(count_receipts(graph), 0);
        assert!(!graph.rules_history.iter().any(|fact| matches!(
            fact.kind,
            HistoryFactKind::Drew {
                player: A,
                card: Some(_),
                ..
            }
        )));
    });
    assert!(matches!(wait, Err(SimulationError::IncompleteKnowledge)));
    answer(&mut chooser, 3, Some(ISLAND));
    answer(&mut game, 3, Some(ISLAND));
}

#[test]
fn old_hand_card_cannot_be_substituted_for_a_draw() {
    let (mut game, mut id) = death_trigger(None);
    choose_at_resolution(&mut game, &mut id);
    for forge_receipt in [false, true] {
        let result = root_with_graph(&game, A, |graph| {
            let choice = graph.pending_object_choice.as_mut().unwrap();
            let old = graph
                .recipient_hand
                .iter()
                .find(|card| !choice.candidates.contains(&card.handle))
                .unwrap()
                .handle;
            let actual = choice.candidates[0];
            choice.candidates[0] = old;
            choice.candidates.sort_unstable();
            if forge_receipt {
                for fact in &mut graph.rules_history {
                    if let HistoryFactKind::Happened {
                        object: SemanticObjectReference::Present(card),
                        happening: Happening::RetainedDraw,
                    } = &mut fact.kind
                        && *card == actual
                    {
                        *card = old;
                    }
                }
            }
        });
        assert!(matches!(result, Err(SimulationError::InvalidObservation)));
    }
}

#[test]
fn limited_and_replacement_draws_are_not_requested_amounts() {
    let (mut limited, mut id) = death_trigger(Some(SPIRIT));
    choose_at_resolution(&mut limited, &mut id);
    let mut copy = root(&limited, A).unwrap();
    answer(&mut copy, 1, None);
    answer(&mut limited, 1, None);

    let (mut replaced, mut id) = death_trigger(Some(REFLECTION));
    resolve(&mut replaced, &mut id);
    for viewer in [A, B] {
        let copy = root_with_graph(&replaced, viewer, |graph| {
            assert!(!graph.pending);
            assert_eq!(count_receipts(graph), 0);
        })
        .unwrap();
        assert_eq!(region(&copy, A, ZoneKind::Hand).len(), 7);
        assert!(region(&copy, A, ZoneKind::Library).is_empty());
    }
}

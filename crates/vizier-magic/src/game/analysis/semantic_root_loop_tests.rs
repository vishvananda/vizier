//! A wait inside a loop over players, and a wait that follows the loop. The
//! root of the deciding player offers the same answers as the game and reaches
//! the same result.
use std::collections::BTreeSet;

use super::library_inspection::{graph_and_bindings_for, independent_from};
use super::truth;
use crate::game::MagicCommand;
use crate::game::test_support::Driver;
use crate::state::{DecisionValue, ZoneKind};
use crate::{
    CardPack, HypotheticalPosition, MagicEngine, PuzzleCard, PuzzleSetup,
    SemanticConcealedGroupAnswer, SemanticDecisionKind, SemanticReferenceGraph,
    SemanticRootHypothesis, SimulationTransition,
};
use vizier_core::{MatchId, PlayerId};

const CARDS: &str = r#"{"oracle_id":"00000000-0000-4000-8000-000000007d01","name":"Generic Lore","layout":"normal","mana_cost":"{0}","type_line":"Sorcery","oracle_text":"Each player draws a card, then discards a card."}
{"oracle_id":"00000000-0000-4000-8000-000000007d02","name":"Generic Guilt","layout":"normal","mana_cost":"{0}","type_line":"Sorcery","oracle_text":"Each player draws two cards, then discards three cards, then loses 4 life."}
{"oracle_id":"00000000-0000-4000-8000-000000007d03","name":"Generic Offer","layout":"normal","mana_cost":"{0}","type_line":"Sorcery","oracle_text":"Each player may draw a card."}
{"oracle_id":"00000000-0000-4000-8000-000000007d04","name":"Generic Foresight","layout":"normal","mana_cost":"{0}","type_line":"Sorcery","oracle_text":"Each player may scry 1."}
{"oracle_id":"00000000-0000-4000-8000-000000007d11","name":"Generic Dredger","layout":"normal","mana_cost":"{0}","type_line":"Creature — Zombie","oracle_text":"Dredge 2","power":"1","toughness":"1"}
{"oracle_id":"00000000-0000-4000-8000-000000007d12","name":"Generic Bear","layout":"normal","mana_cost":"{0}","type_line":"Creature — Bear","oracle_text":"","power":"2","toughness":"2"}
{"oracle_id":"00000000-0000-4000-8000-000000007d13","name":"Generic Land","layout":"normal","type_line":"Land","oracle_text":"{T}: Add {C}."}"#;

/// The spell of player 1. Each player has two cards in hand, five cards in the
/// library and, with `dredge`, a card that can replace a draw.
fn waiting(spell: &str, dredge: bool) -> MagicEngine {
    let pack = CardPack::from_json_lines(CARDS).expect("pack");
    let mut rows = vec![(spell, ZoneKind::Hand, PlayerId(1))];
    for owner in [PlayerId(1), PlayerId(2)] {
        rows.extend([
            ("Generic Bear", ZoneKind::Hand, owner),
            ("Generic Land", ZoneKind::Hand, owner),
        ]);
        rows.extend([("Generic Bear", ZoneKind::Library, owner); 5]);
        if dredge {
            rows.push(("Generic Dredger", ZoneKind::Graveyard, owner));
        }
    }
    let cards = rows
        .into_iter()
        .map(|(name, zone, owner)| PuzzleCard {
            definition: pack.id_for_name(name).expect(name),
            owner,
            zone,
            tapped: false,
            plus_one_counters: 0,
            attached_to: None,
        })
        .collect();
    let definition = pack.id_for_name(spell).expect(spell);
    let mut engine = MagicEngine::new_puzzle(
        MatchId([245; 16]),
        [246; 32],
        pack,
        &PuzzleSetup {
            life: [20, 20],
            cards,
        },
    )
    .expect("puzzle");
    let object = *engine
        .objects_in(engine.location(ZoneKind::Hand, Some(PlayerId(1))))
        .iter()
        .find(|object| engine.card_definition(**object) == Some(definition))
        .expect("spell in hand");
    let mut driver = Driver::new();
    driver.commit(&mut engine, PlayerId(1), MagicCommand::CastSpell { object });
    driver.pass_holder(&mut engine);
    let outcome = driver.pass_holder(&mut engine);
    // A wait after a committed step reports that step, so only the record of
    // the pause shows that the resolution waits.
    assert!(engine.in_flight.is_some(), "{spell} must wait: {outcome:?}");
    engine
}

/// The hidden facts of the game. They include the hand cards that an earlier
/// player chose and that the deciding player does not see (rule 101.4a).
fn hidden_facts(engine: &MagicEngine, graph: &SemanticReferenceGraph) -> SemanticRootHypothesis {
    let mut hypothesis = truth(engine, graph);
    let cursor = engine.in_flight.as_ref().expect("cursor");
    for (ordinal, selection) in cursor.object_group_selections.iter().enumerate() {
        let player = engine
            .owner(*selection.objects.first().expect("a chosen card"))
            .expect("owner");
        if player == graph.viewer {
            continue;
        }
        let hand = engine.objects_in(engine.location(ZoneKind::Hand, Some(player)));
        let hand_slots = selection
            .objects
            .iter()
            .map(|object| {
                let slot = hand.iter().position(|card| card == object);
                u32::try_from(slot.expect("a card in hand")).expect("slot")
            })
            .collect();
        hypothesis.concealed_group_answers.insert(
            u32::try_from(ordinal).expect("ordinal"),
            SemanticConcealedGroupAnswer { player, hand_slots },
        );
    }
    hypothesis
}

/// Compare the game and the root of the deciding player at each wait, then
/// follow the first answer. The result names the players that decided and the
/// visits that waited inside the loop.
fn every_wait(spell: &str, dredge: bool) -> (BTreeSet<PlayerId>, BTreeSet<u32>) {
    let mut engine = waiting(spell, dredge);
    let mut players = BTreeSet::new();
    let mut visits = BTreeSet::new();
    for _ in 0..8 {
        let Some(player) = engine
            .in_flight
            .as_ref()
            .map(|cursor| cursor.decision_player)
        else {
            return (players, visits);
        };
        players.insert(player);
        let (graph, bindings) = graph_and_bindings_for(&engine, player);
        visits.extend(
            graph
                .resolution_progress
                .as_ref()
                .and_then(|progress| progress.visit),
        );
        let native = HypotheticalPosition::new(engine.clone(), 1, bindings);
        let root = independent_from(&engine, &graph, &hidden_facts(&engine, &graph));
        let answers = native.pending_answers(128).expect("answers");
        assert_eq!(answers, root.pending_answers(128).expect("root answers"));
        // An offer is accepted, so that the loop that follows also waits.
        let answer = answers
            .choices
            .iter()
            .find(|choice| {
                matches!(
                    choice.kind,
                    SemanticDecisionKind::Boolean(true)
                        | SemanticDecisionKind::Scalar(DecisionValue::Bool(true))
                )
            })
            .or_else(|| answers.choices.first())
            .expect("an answer")
            .clone();
        let SimulationTransition::Complete {
            position: actual, ..
        } = native.fork_after_answer(&answer, 100_000).expect("answer")
        else {
            panic!("{spell}: the answer did not finish its boundary");
        };
        let SimulationTransition::Complete {
            position: restored, ..
        } = root
            .fork_after_answer(&answer, 100_000)
            .expect("root answer")
        else {
            panic!("{spell}: the root answer did not finish its boundary");
        };
        assert_eq!(
            restored
                .engine
                .semantic_reference_graph(player)
                .expect("root result"),
            actual
                .engine
                .semantic_reference_graph(player)
                .expect("native result"),
        );
        engine = *actual.engine;
    }
    panic!("{spell} does not finish");
}

#[test]
fn roots_follow_a_draw_that_waits_in_the_loop() {
    let (players, visits) = every_wait("Generic Lore", true);
    assert_eq!(players, BTreeSet::from([PlayerId(1), PlayerId(2)]));
    assert!(visits.contains(&1), "{visits:?}");
}

#[test]
fn roots_follow_the_choices_after_a_loop_of_draws() {
    let (players, visits) = every_wait("Generic Guilt", false);
    assert_eq!(players, BTreeSet::from([PlayerId(1), PlayerId(2)]));
    assert!(visits.is_empty(), "{visits:?}");
}

/// Each player answers inside the first loop. The draws of the accepting
/// players wait inside the second loop.
#[test]
fn roots_follow_an_offer_and_the_draws_of_the_accepting_players() {
    let (players, visits) = every_wait("Generic Offer", true);
    assert_eq!(players, BTreeSet::from([PlayerId(1), PlayerId(2)]));
    assert!(visits.contains(&1), "{visits:?}");
}

#[test]
fn roots_follow_an_offer_and_the_scries_of_the_accepting_players() {
    let (players, visits) = every_wait("Generic Foresight", false);
    assert_eq!(players, BTreeSet::from([PlayerId(1), PlayerId(2)]));
    assert!(visits.contains(&1), "{visits:?}");
}

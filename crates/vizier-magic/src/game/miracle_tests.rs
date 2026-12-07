//! Native sequencing, reveal decline and checkpoint contracts.
use super::test_support::{Driver, object_in};
use crate::state::ZoneKind;
use crate::{CardPack, MagicCommand, MagicEngine, MagicOutcome};
use vizier_core::{MatchId, PlayerId};
const DRAW: &str = "00000000-0000-4000-8000-000000729490";
const SUBJECT: &str = "00000000-0000-4000-8000-000000729491";
const SPARE: &str = "00000000-0000-4000-8000-000000729492";
const CARDS: &str = concat!(
    r#"{"oracle_id":"00000000-0000-4000-8000-000000729490","name":"Generic Draw Spell","layout":"normal","mana_cost":"{0}","type_line":"Instant","oracle_text":"Draw two cards."}"#,
    "\n",
    r#"{"oracle_id":"00000000-0000-4000-8000-000000729491","name":"Generic Miracle Creature","layout":"normal","mana_cost":"{5}","type_line":"Creature","oracle_text":"Miracle {0}","power":"2","toughness":"2"}"#,
    "\n",
    r#"{"oracle_id":"00000000-0000-4000-8000-000000729492","name":"Generic Later Card","layout":"normal","mana_cost":"{0}","type_line":"Creature","oracle_text":"","power":"1","toughness":"1"}"#,
);
pub(super) fn first_draw_pauses_before_later_cards_and_casts_only_from_the_trigger() {
    for reveal in [false, true] {
        run(reveal, true);
    }
    run(true, false);
}
fn run(reveal: bool, cast: bool) {
    let pack = CardPack::from_json_lines(CARDS).unwrap();
    let setup = crate::PuzzleSetup {
        life: [20, 20],
        cards: [
            (DRAW, ZoneKind::Hand),
            (SPARE, ZoneKind::Library),
            (SUBJECT, ZoneKind::Library),
        ]
        .map(|(oracle, zone)| crate::PuzzleCard {
            definition: pack.id_for_oracle(oracle).unwrap(),
            owner: PlayerId(1),
            zone,
            tapped: false,
            plus_one_counters: 0,
            attached_to: None,
        })
        .into(),
    };
    let mut engine = MagicEngine::new_puzzle(MatchId([94; 16]), [94; 32], pack, &setup).unwrap();
    let mut driver = Driver::new();
    let draw = object_in(&engine, Some(PlayerId(1)), ZoneKind::Hand, DRAW);
    driver.commit(
        &mut engine,
        PlayerId(1),
        MagicCommand::CastSpell { object: draw },
    );
    for _ in 0..4 {
        if engine.pending_object_group_decision().is_some() {
            break;
        }
        driver.pass_holder(&mut engine);
    }
    let choice = engine
        .pending_object_group_decision()
        .expect("first-draw reveal");
    assert_eq!(choice.kind, crate::ObjectGroupChoiceKind::MiracleReveal);
    let card = object_in(&engine, Some(PlayerId(1)), ZoneKind::Hand, SUBJECT);
    assert_eq!(choice.candidates, vec![card]);
    assert_eq!(
        engine
            .objects_in(engine.location(ZoneKind::Library, Some(PlayerId(1))))
            .len(),
        1,
        "later draws wait for reveal"
    );
    assert!(
        super::miracle::cost_id(&engine, card, PlayerId(1)).is_none(),
        "reveal prompt is no casting permission"
    );
    assert_recipient_roots(&engine);
    driver.checkpoint(&engine);
    driver.next_command = engine.pending_command_id().unwrap().0;
    driver.commit(
        &mut engine,
        PlayerId(1),
        choice
            .choose(if reveal { vec![card] } else { Vec::new() })
            .unwrap(),
    );
    assert_eq!(
        engine
            .objects_in(engine.location(ZoneKind::Library, Some(PlayerId(1))))
            .len(),
        0
    );
    if !reveal {
        assert!(engine.stack_objects().is_empty());
        return;
    }
    for _ in 0..4 {
        if engine.pending_object_choice_decision().is_some() {
            break;
        }
        driver.pass_holder(&mut engine);
    }
    let choice = engine
        .pending_object_choice_decision()
        .expect("linked optional cast");
    assert_eq!(choice.candidates, vec![card]);
    assert_recipient_roots(&engine);
    assert!(
        engine
            .semantic_reference_graph(PlayerId(2))
            .unwrap()
            .visible_other_hands
            .iter()
            .any(|row| Some(row.definition) == engine.card_definition(card))
    );
    if !cast {
        driver.next_command = engine.pending_command_id().unwrap().0;
        driver.commit(
            &mut engine,
            PlayerId(1),
            MagicCommand::DecisionCancellation {
                decision_id: choice.id,
                decision_revision: choice.expected_revision,
            },
        );
        assert!(engine.stack_objects().is_empty());
        assert!(
            engine
                .semantic_reference_graph(PlayerId(2))
                .unwrap()
                .visible_other_hands
                .is_empty(),
            "the reveal expires when its linked trigger finishes"
        );
        assert!(super::miracle::cost_id(&engine, card, PlayerId(1)).is_none());
        return;
    }
    driver.checkpoint(&engine);
    driver.next_command = engine.pending_command_id().unwrap().0;
    let outcome = driver.submit(
        &mut engine,
        PlayerId(1),
        MagicCommand::ChooseObject {
            decision_id: choice.id,
            decision_revision: choice.expected_revision,
            object: card,
        },
        String::new(),
    );
    assert!(matches!(outcome, MagicOutcome::Committed(_)), "{outcome:?}");
    for _ in 0..4 {
        if engine.stack_objects().is_empty() {
            break;
        }
        driver.pass_holder(&mut engine);
    }
    let _ = object_in(&engine, None, ZoneKind::Battlefield, SUBJECT);
}

fn assert_recipient_roots(engine: &MagicEngine) {
    for viewer in [PlayerId(1), PlayerId(2)] {
        let graph = engine
            .semantic_reference_graph(viewer)
            .expect("Miracle graph");
        if viewer == PlayerId(1) && engine.pending_object_group_decision().is_some() {
            assert!(
                graph.pending_object_group.is_some(),
                "missing reveal export: {graph:#?}"
            );
        }
        if viewer == PlayerId(2) && engine.pending_object_group_decision().is_some() {
            assert!(graph.pending_object_group.is_none());
            assert!(graph.recipient_hand.is_empty());
            continue;
        }
        let hypothesis = super::test_support::recipient_truth(engine, &graph);
        let root = MagicEngine::from_semantic_graph(
            MatchId([95; 16]),
            [95; 32],
            engine.pack.clone(),
            &graph,
            &hypothesis,
        )
        .unwrap_or_else(|error| {
            panic!("independent Miracle root {viewer:?}: {error:?}; {graph:#?}")
        });
        if viewer == PlayerId(1) && engine.pending_object_group_decision().is_some() {
            assert!(
                graph.pending_object_group.is_some(),
                "reveal prompt must be admitted"
            );
            assert!(root.pending_object_group_decision().is_some());
        }
        if viewer == PlayerId(1) && engine.pending_object_choice_decision().is_some() {
            assert!(
                graph.pending_object_choice.is_some(),
                "linked cast must be admitted"
            );
            assert!(root.pending_object_choice_decision().is_some());
        }
    }
}

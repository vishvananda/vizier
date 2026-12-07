use super::test_support::{Driver, engine_with_card_source_and_opening, move_to_zone, object_in};
use crate::state::{
    HistoryFactKind, HistoryObservation, HistoryObservationKind, ObjectReference, RulesHistory,
    ZoneKind,
};
use vizier_core::{MatchId, PlayerId};
const SUBJECT: &str = "00000000-0000-4000-8000-000000000001";
const SPELL: &str = "00000000-0000-4000-8000-000000000002";
const CARDS: &str = concat!(
    r#"{"oracle_id":"00000000-0000-4000-8000-000000000001","name":"Generic Target Adept","layout":"normal","mana_cost":"{0}","type_line":"Creature","oracle_text":"Valiant — Whenever this creature becomes the target of a spell or ability you control for the first time each turn, put a +1/+1 counter on it.","power":"2","toughness":"5"}"#,
    "\n",
    r#"{"oracle_id":"00000000-0000-4000-8000-000000000002","name":"Generic Targeting Spell","layout":"normal","mana_cost":"{0}","type_line":"Instant","oracle_text":"Target creature gets +0/+1 until end of turn."}"#,
);

pub(crate) fn targeting_history_retains_occurrences_forgets_departed_incarnations_and_resets() {
    let mut history = RulesHistory::<u32, u32, u32>::default();
    let event = HistoryObservation {
        flow: 1,
        turn: 2,
        kind: HistoryObservationKind::FriendlyTargeted { object: 10 },
    };
    history.observe(&event).unwrap();
    history.observe(&event).unwrap();
    assert_eq!(history.facts.len(), 2);
    assert!(history.at_turn(&1, &3).facts.is_empty());
    assert_eq!(history.at_turn(&2, &3).facts.len(), 2);
    history.follow_departure(&10, &110);
    assert!(history.facts.is_empty());
    history
        .observe(&HistoryObservation {
            kind: HistoryObservationKind::FriendlyTargeted { object: 11 },
            ..event
        })
        .unwrap();
    assert!(matches!(
        history.facts[0].kind,
        HistoryFactKind::FriendlyTargeted { object: 11 }
    ));
}

pub(crate) fn friendly_target_ordinal_survives_checkpoint_and_both_independent_roots() {
    let mut engine = engine_with_card_source_and_opening(
        MatchId([85; 16]),
        CARDS,
        &[SUBJECT, SPELL, SPELL],
        &[SUBJECT, SPELL, SPELL],
        3,
    );
    let subject = object_in(&engine, Some(PlayerId(1)), ZoneKind::Hand, SUBJECT);
    let role = super::actions::permanent(PlayerId(1), engine.state.next_timestamp, false);
    move_to_zone(&mut engine, subject, ZoneKind::Battlefield, None, role, 0);
    let subject = object_in(&engine, None, ZoneKind::Battlefield, SUBJECT);
    let mut driver = Driver::new();
    let first = object_in(&engine, Some(PlayerId(1)), ZoneKind::Hand, SPELL);
    driver.cast_target(
        &mut engine,
        PlayerId(1),
        first,
        crate::Target::Object(subject),
    );
    assert_eq!(engine.stack_objects().len(), 2);
    driver.checkpoint(&engine);
    assert_independent(&engine);
    while !engine.stack_objects().is_empty() {
        driver.resolve(&mut engine);
    }
    let second = object_in(&engine, Some(PlayerId(1)), ZoneKind::Hand, SPELL);
    driver.cast_target(
        &mut engine,
        PlayerId(1),
        second,
        crate::Target::Object(subject),
    );
    assert_eq!(
        engine.stack_objects().len(),
        1,
        "second targeting does not trigger"
    );
    assert_eq!(engine.rules_query().active_game().rules_history.facts.iter().filter(|f| matches!(f.kind, HistoryFactKind::FriendlyTargeted { object: ObjectReference::Live(id) } if id == subject)).count(), 2);
    assert_independent(&engine);
}

fn assert_independent(engine: &crate::MagicEngine) {
    for viewer in [PlayerId(1), PlayerId(2)] {
        let graph = engine
            .semantic_reference_graph(viewer)
            .expect("recipient graph");
        let mut independent = crate::MagicEngine::from_semantic_graph(
            MatchId([86; 16]),
            [86; 32],
            engine.card_pack().clone(),
            &graph,
            &super::test_support::recipient_truth(engine, &graph),
        )
        .expect("independent root");
        assert_eq!(independent.semantic_reference_graph(viewer).unwrap(), graph);
        let mut reference = engine.clone();
        for candidate in [&mut independent, &mut reference] {
            let mut driver = Driver::new();
            driver.next_command = 100;
            while !candidate.stack_objects().is_empty() {
                driver.resolve(candidate);
            }
        }
        assert_eq!(
            independent.semantic_reference_graph(viewer).unwrap(),
            reference.semantic_reference_graph(viewer).unwrap()
        );
    }
}

#[test]
fn friendly_target_ordinals_are_separate_for_concurrent_and_returned_permanents() {
    let opening = [SUBJECT, SUBJECT, SPELL, SPELL, SPELL];
    let mut engine =
        engine_with_card_source_and_opening(MatchId([87; 16]), CARDS, &opening, &opening, 5);
    let mut subjects = Vec::new();
    for _ in 0..2 {
        let subject = object_in(&engine, Some(PlayerId(1)), ZoneKind::Hand, SUBJECT);
        let role = super::actions::permanent(PlayerId(1), engine.state.next_timestamp, false);
        move_to_zone(&mut engine, subject, ZoneKind::Battlefield, None, role, 0);
        subjects.push(
            *engine
                .objects_in(engine.location(ZoneKind::Battlefield, None))
                .last()
                .unwrap(),
        );
    }
    assert_ne!(subjects[0], subjects[1]);
    let mut driver = Driver::new();
    for subject in &subjects {
        let spell = object_in(&engine, Some(PlayerId(1)), ZoneKind::Hand, SPELL);
        driver.cast_target(
            &mut engine,
            PlayerId(1),
            spell,
            crate::Target::Object(*subject),
        );
        assert_eq!(
            engine.stack_objects().len(),
            2,
            "each incarnation has its own first targeting"
        );
        assert_independent(&engine);
        while !engine.stack_objects().is_empty() {
            driver.resolve(&mut engine);
        }
    }
    move_to_zone(
        &mut engine,
        subjects[0],
        ZoneKind::Hand,
        Some(PlayerId(1)),
        crate::state::ObjectRole::ZoneCard,
        driver.next_command,
    );
    driver.next_command += 1;
    let returned = object_in(&engine, Some(PlayerId(1)), ZoneKind::Hand, SUBJECT);
    let role = super::actions::permanent(PlayerId(1), engine.state.next_timestamp, false);
    move_to_zone(
        &mut engine,
        returned,
        ZoneKind::Battlefield,
        None,
        role,
        driver.next_command,
    );
    driver.next_command += 1;
    let returned = engine
        .objects_in(engine.location(ZoneKind::Battlefield, None))
        .iter()
        .copied()
        .find(|id| *id != subjects[1])
        .unwrap();
    assert_ne!(returned, subjects[0], "return creates a fresh incarnation");
    let spell = object_in(&engine, Some(PlayerId(1)), ZoneKind::Hand, SPELL);
    driver.cast_target(
        &mut engine,
        PlayerId(1),
        spell,
        crate::Target::Object(returned),
    );
    assert_eq!(
        engine.stack_objects().len(),
        2,
        "prior incarnation does not consume the first targeting"
    );
    driver.checkpoint(&engine);
    assert_independent(&engine);
}

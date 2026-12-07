use super::test_support::{Driver, engine_with_card_source_and_opening, move_to_zone, object_in};
use crate::state::ZoneKind;
use vizier_core::{MatchId, PlayerId};

const SUBJECT: &str = "00000000-0000-4000-8000-000000000001";
const SPELL: &str = "00000000-0000-4000-8000-000000000002";
const CARDS: &str = concat!(
    r#"{"oracle_id":"00000000-0000-4000-8000-000000000001","name":"Generic Fragile Subject","layout":"normal","mana_cost":"{0}","type_line":"Creature","oracle_text":"When this creature becomes the target of a spell or ability, sacrifice it.","power":"2","toughness":"5"}"#,
    "\n",
    r#"{"oracle_id":"00000000-0000-4000-8000-000000000002","name":"Generic Targeting Spell","layout":"normal","mana_cost":"{0}","type_line":"Instant","oracle_text":"Target creature gets +1/+1 until end of turn."}"#,
);

pub(crate) fn either_controller_targets_sacrifice_above_the_spell_and_checkpoint() {
    for caster in [PlayerId(1), PlayerId(2)] {
        let mut engine = engine_with_card_source_and_opening(
            MatchId([83; 16]),
            CARDS,
            &[SUBJECT, SPELL],
            &[SUBJECT, SPELL],
            2,
        );
        let subject = object_in(&engine, Some(PlayerId(1)), ZoneKind::Hand, SUBJECT);
        let role = super::actions::permanent(PlayerId(1), engine.state.next_timestamp, false);
        move_to_zone(&mut engine, subject, ZoneKind::Battlefield, None, role, 0);
        let subject = object_in(&engine, None, ZoneKind::Battlefield, SUBJECT);
        let spell = object_in(&engine, Some(caster), ZoneKind::Hand, SPELL);
        assert_recipient_roots_and_resolution(&engine);
        let mut driver = Driver::new();
        if caster == PlayerId(2) {
            driver.pass_holder(&mut engine);
        }
        driver.cast_target(&mut engine, caster, spell, crate::Target::Object(subject));
        assert_eq!(
            engine.stack_objects().len(),
            2,
            "sacrifice is a stacked trigger"
        );
        assert!(
            engine
                .objects_in(engine.location(ZoneKind::Battlefield, None))
                .contains(&subject)
        );
        assert_recipient_roots_and_resolution(&engine);
        driver.checkpoint(&engine);
        driver.pass_holder(&mut engine);
        driver.pass_holder(&mut engine);
        assert_eq!(
            engine.stack_objects().len(),
            1,
            "trigger resolves above the spell"
        );
        assert!(
            !engine
                .objects_in(engine.location(ZoneKind::Battlefield, None))
                .contains(&subject)
        );
        object_in(&engine, Some(PlayerId(1)), ZoneKind::Graveyard, SUBJECT);
        assert_recipient_roots_and_resolution(&engine);
        driver.checkpoint(&engine);
        driver.resolve(&mut engine);
        assert_recipient_roots_and_resolution(&engine);
        assert!(
            engine.stack_objects().is_empty(),
            "spell loses its only target"
        );
    }
}

/// Both recipients reconstruct the same typed source trigger and its successor.
fn assert_recipient_roots_and_resolution(engine: &crate::MagicEngine) {
    for viewer in [PlayerId(1), PlayerId(2)] {
        let graph = engine
            .semantic_reference_graph(viewer)
            .expect("recipient graph");
        let hypothesis = super::test_support::recipient_truth(engine, &graph);
        let mut independent = crate::MagicEngine::from_semantic_graph(
            MatchId([84; 16]),
            [84; 32],
            engine.card_pack().clone(),
            &graph,
            &hypothesis,
        )
        .expect("independent recipient root");
        assert_eq!(
            independent
                .semantic_reference_graph(viewer)
                .expect("independent graph"),
            graph
        );
        let mut reference = engine.clone();
        for candidate in [&mut independent, &mut reference] {
            let mut driver = Driver::new();
            driver.next_command = 100;
            while !candidate.stack_objects().is_empty() {
                driver.resolve(candidate);
            }
        }
        assert_eq!(
            independent
                .semantic_reference_graph(viewer)
                .expect("resolved independent"),
            reference
                .semantic_reference_graph(viewer)
                .expect("resolved native")
        );
    }
}

#[test]
fn pending_sacrifices_bind_exact_incarnations_and_independent_sources() {
    for reenter in [false, true] {
        let mut engine = engine_with_card_source_and_opening(
            MatchId([85; 16]),
            CARDS,
            &[SUBJECT, SPELL, SPELL],
            &[SUBJECT, SPELL, SPELL],
            3,
        );
        let mut subjects = Vec::new();
        for player in [PlayerId(1), PlayerId(2)] {
            let subject = object_in(&engine, Some(player), ZoneKind::Hand, SUBJECT);
            let role = super::actions::permanent(player, engine.state.next_timestamp, false);
            move_to_zone(&mut engine, subject, ZoneKind::Battlefield, None, role, 0);
            let subject = engine
                .objects_in(engine.location(ZoneKind::Battlefield, None))
                .iter()
                .copied()
                .find(|object| engine.rules_query().controller(*object) == Some(player))
                .unwrap();
            subjects.push(subject);
        }
        let mut driver = Driver::new();
        for subject in &subjects {
            let spell = object_in(&engine, Some(PlayerId(1)), ZoneKind::Hand, SPELL);
            driver.cast_target(
                &mut engine,
                PlayerId(1),
                spell,
                crate::Target::Object(*subject),
            );
        }
        assert_eq!(engine.stack_objects().len(), 4);
        if reenter {
            move_to_zone(
                &mut engine,
                subjects[1],
                ZoneKind::Hand,
                Some(PlayerId(2)),
                crate::state::ObjectRole::ZoneCard,
                90,
            );
            let returned = object_in(&engine, Some(PlayerId(2)), ZoneKind::Hand, SUBJECT);
            let role = super::actions::permanent(PlayerId(2), engine.state.next_timestamp, false);
            move_to_zone(&mut engine, returned, ZoneKind::Battlefield, None, role, 91);
            let fresh = engine
                .objects_in(engine.location(ZoneKind::Battlefield, None))
                .iter()
                .copied()
                .find(|object| *object != subjects[0])
                .unwrap();
            assert_ne!(subjects[1], fresh);
            subjects[1] = fresh;
        }
        assert_recipient_roots_and_resolution(&engine);
        driver.checkpoint(&engine);
        driver.resolve(&mut engine);
        let battlefield = engine.objects_in(engine.location(ZoneKind::Battlefield, None));
        assert!(
            battlefield.contains(&subjects[0]),
            "the other source's trigger has not resolved"
        );
        assert_eq!(
            battlefield.contains(&subjects[1]),
            reenter,
            "a pending sacrifice cannot follow a source across zones"
        );
        while !engine.stack_objects().is_empty() {
            driver.resolve(&mut engine);
        }
        assert!(
            !engine
                .objects_in(engine.location(ZoneKind::Battlefield, None))
                .contains(&subjects[0])
        );
        assert_eq!(
            engine
                .objects_in(engine.location(ZoneKind::Battlefield, None))
                .contains(&subjects[1]),
            reenter
        );
        assert_recipient_roots_and_resolution(&engine);
    }
}

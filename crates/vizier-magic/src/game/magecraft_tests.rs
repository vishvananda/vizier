use crate::game::test_support::{
    Driver, engine_with_card_source_and_opening, move_to_zone, object_in,
};
use crate::game::{MagicCommand, query::RulesQuery};
use crate::state::{ObjectRole, ZoneKind};
use vizier_core::{MatchId, PlayerId};

const SUBJECT: &str = "00000000-0000-4000-8000-00000000a831";
const SPELL: &str = "00000000-0000-4000-8000-00000000a832";
const COPY: &str = "00000000-0000-4000-8000-00000000a833";

pub(in crate::game::triggers) fn copies_trigger_for_the_copier_once_and_do_not_count_as_casts() {
    for spell_type in ["Instant", "Sorcery"] {
        for copier in [PlayerId(1), PlayerId(2)] {
            let cards = format!(
                "{}\n{}\n{}",
                serde_json::json!({
                    "oracle_id": SUBJECT, "name": "Generic Magecraft Runtime Subject", "layout": "normal",
                    "type_line": "Creature", "power": "2", "toughness": "5",
                    "oracle_text": "Magecraft — Whenever you cast or copy an instant or sorcery spell, you gain 2 life.",
                    "keywords": ["Magecraft"]
                }),
                serde_json::json!({
                    "oracle_id": SPELL, "name": "Generic Magecraft Runtime Spell", "layout": "normal",
                    "mana_cost": "{0}", "type_line": spell_type, "oracle_text": "You gain 1 life."
                }),
                serde_json::json!({
                    "oracle_id": COPY, "name": "Generic Magecraft Runtime Copy", "layout": "normal", "mana_cost": "{0}",
                    "type_line": "Instant",
                    "oracle_text": "Copy target instant or sorcery spell, except that the copy is red. You may choose new targets for the copy."
                })
            );
            let mut engine = engine_with_card_source_and_opening(
                MatchId([83; 16]),
                &cards,
                &[SUBJECT, SPELL, COPY],
                &[SUBJECT, SPELL, COPY],
                3,
            );
            let subject = object_in(&engine, Some(PlayerId(1)), ZoneKind::Hand, SUBJECT);
            let role =
                crate::game::actions::permanent(PlayerId(1), engine.state.next_timestamp, false);
            move_to_zone(&mut engine, subject, ZoneKind::Battlefield, None, role, 0);
            let mut driver = Driver::new();
            let spell = object_in(&engine, Some(PlayerId(1)), ZoneKind::Hand, SPELL);
            driver.commit(
                &mut engine,
                PlayerId(1),
                MagicCommand::CastSpell { object: spell },
            );
            assert_eq!(
                engine.stack_objects().len(),
                2,
                "cast plus Magecraft trigger"
            );
            driver.resolve(&mut engine);
            let original = engine.stack_objects()[0];
            if copier == PlayerId(2) {
                driver.pass_holder(&mut engine);
            }
            let copy = object_in(&engine, Some(copier), ZoneKind::Hand, COPY);
            driver.cast_target(&mut engine, copier, copy, crate::Target::Object(original));
            if copier == PlayerId(1) {
                driver.resolve(&mut engine);
            }
            // The copying spell has no target choices to change on the copied spell.
            driver.pass_window(&mut engine);
            assert_eq!(
                engine.stack_objects().len(),
                if copier == PlayerId(1) { 3 } else { 2 }
            );
            if copier == PlayerId(1) {
                assert!(matches!(
                    engine
                        .state
                        .objects()
                        .get(*engine.stack_objects().last().unwrap())
                        .unwrap()
                        .role,
                    ObjectRole::StackAbility(_)
                ));
                driver.resolve(&mut engine);
            }
            driver.resolve(&mut engine);
            driver.resolve(&mut engine);
            let query =
                RulesQuery::for_engine_flow(&engine, engine.state.active_flow_address()).unwrap();
            assert_eq!(
                query.active_game().players[&PlayerId(1)].life.get(),
                if copier == PlayerId(1) { 28 } else { 23 }
            );
            assert_eq!(
                query.active_game().players[&PlayerId(2)].life.get(),
                if copier == PlayerId(1) { 20 } else { 21 }
            );
            assert_eq!(
                query.active_game().players[&PlayerId(1)]
                    .turn_usage
                    .spells_cast
                    .get(),
                if copier == PlayerId(1) { 2 } else { 1 }
            );
        }
    }
}

#[test]
fn concurrent_magecraft_pumps_bind_exact_incarnations_and_expire() {
    let cards = format!(
        "{}\n{}",
        serde_json::json!({
            "oracle_id": SUBJECT, "name": "Generic Concurrent Magecraft", "layout": "normal",
            "type_line": "Creature", "power": "2", "toughness": "5",
            "oracle_text": "Whenever you cast or copy an instant or sorcery spell, this creature gets +2/+2 until end of turn."
        }),
        serde_json::json!({
            "oracle_id": SPELL, "name": "Generic Magecraft Spell", "layout": "normal",
            "mana_cost": "{0}", "type_line": "Instant", "oracle_text": "You gain 1 life."
        })
    );
    let a = PlayerId(1);
    let mut engine = engine_with_card_source_and_opening(
        MatchId([84; 16]),
        &cards,
        &[SUBJECT, SUBJECT, SPELL, SPELL, SPELL],
        &[SPELL, SPELL, SPELL, SPELL, SPELL],
        5,
    );
    for player in [a, PlayerId(2)] {
        let reserve = object_in(&engine, Some(player), ZoneKind::Hand, SPELL);
        move_to_zone(
            &mut engine,
            reserve,
            ZoneKind::Library,
            Some(player),
            ObjectRole::ZoneCard,
            0,
        );
    }
    for _ in 0..2 {
        let subject = object_in(&engine, Some(a), ZoneKind::Hand, SUBJECT);
        let role = crate::game::actions::permanent(a, engine.state.next_timestamp, false);
        move_to_zone(&mut engine, subject, ZoneKind::Battlefield, None, role, 0);
    }
    let subjects = engine
        .objects_in(engine.location(ZoneKind::Battlefield, None))
        .to_vec();
    let mut driver = Driver::new();
    let spell = object_in(&engine, Some(a), ZoneKind::Hand, SPELL);
    driver.commit(&mut engine, a, MagicCommand::CastSpell { object: spell });
    if let Some(pending) = engine.pending_trigger_order_decision() {
        let player = pending.player;
        let command = pending.choose(pending.candidates.clone()).unwrap();
        driver.commit(&mut engine, player, command);
    }
    assert_eq!(engine.stack_objects().len(), 3);
    move_to_zone(
        &mut engine,
        subjects[0],
        ZoneKind::Hand,
        Some(a),
        ObjectRole::ZoneCard,
        0,
    );
    let returned = object_in(&engine, Some(a), ZoneKind::Hand, SUBJECT);
    let role = crate::game::actions::permanent(a, engine.state.next_timestamp, false);
    move_to_zone(&mut engine, returned, ZoneKind::Battlefield, None, role, 0);
    let new_subject = engine
        .objects_in(engine.location(ZoneKind::Battlefield, None))
        .iter()
        .copied()
        .find(|id| *id != subjects[1])
        .unwrap();
    assert_ne!(new_subject, subjects[0]);
    driver.checkpoint(&engine);
    for _ in 0..3 {
        driver.resolve(&mut engine);
    }
    assert_eq!(
        engine
            .current_characteristics(new_subject)
            .unwrap()
            .power
            .map(vizier_core::CheckedI64::get),
        Some(2)
    );
    assert_eq!(
        engine
            .current_characteristics(subjects[1])
            .unwrap()
            .power
            .map(vizier_core::CheckedI64::get),
        Some(4)
    );
    let spell = object_in(&engine, Some(a), ZoneKind::Hand, SPELL);
    driver.commit(&mut engine, a, MagicCommand::CastSpell { object: spell });
    if let Some(pending) = engine.pending_trigger_order_decision() {
        let player = pending.player;
        let command = pending.choose(pending.candidates.clone()).unwrap();
        driver.commit(&mut engine, player, command);
    }
    assert_eq!(engine.stack_objects().len(), 3);
    for _ in 0..3 {
        driver.resolve(&mut engine);
    }
    assert_eq!(
        engine
            .current_characteristics(new_subject)
            .unwrap()
            .power
            .map(vizier_core::CheckedI64::get),
        Some(4)
    );
    assert_eq!(
        engine
            .current_characteristics(subjects[1])
            .unwrap()
            .power
            .map(vizier_core::CheckedI64::get),
        Some(6)
    );
    driver.finish_turn(&mut engine);
    for object in [new_subject, subjects[1]] {
        let current = engine.current_characteristics(object).unwrap();
        assert_eq!(
            (
                current.power.map(vizier_core::CheckedI64::get),
                current.toughness.map(vizier_core::CheckedI64::get)
            ),
            (Some(2), Some(5))
        );
    }
}

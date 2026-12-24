//! Node-trigger capture facts survive catalog admission and gameplay.
use super::test_support::{
    Driver, assert_recipient_roots, engine_with_cardpack_and_opening, move_to_zone,
    node_fixture_pack, object_in,
};
use crate::state::{DamageState, ObjectRole, PermanentState, TypedValue, ZoneKind};
use crate::{AbilityActivation, MagicCommand};
use vizier_core::{CheckedI64, MatchId, PlayerId};

const SUBJECT: &str = "00000000-0000-4000-8000-00000000f611";
const PLAIN: &str = "00000000-0000-4000-8000-00000000f612";
const FILLER: &str = "00000000-0000-4000-8000-00000000f613";

#[test]
fn undying_uses_the_zone_change_successor_after_sacrifice() {
    let cards = format!(
        "{}\n{}",
        serde_json::json!({"oracle_id": SUBJECT, "name": "Undying Probe", "layout": "normal",
            "mana_cost": "{0}", "type_line": "Creature — Human", "power": "2", "toughness": "2",
            "oracle_text": "Undying\n{0}, Sacrifice this creature: You gain 1 life.", "keywords": ["Undying"]}),
        serde_json::json!({"oracle_id": PLAIN, "name": "Plain Probe", "layout": "normal",
            "mana_cost": "{0}", "type_line": "Creature — Human", "power": "2", "toughness": "2", "oracle_text": ""})
    );
    let pack = node_fixture_pack(&cards);
    let mut engine =
        engine_with_cardpack_and_opening(MatchId([117; 16]), pack, &[SUBJECT; 40], &[PLAIN; 40], 1);
    let card = object_in(&engine, Some(PlayerId(1)), ZoneKind::Hand, SUBJECT);
    let timestamp = engine.state.next_timestamp;
    move_to_zone(
        &mut engine,
        card,
        ZoneKind::Battlefield,
        None,
        ObjectRole::Permanent(PermanentState {
            base_controller: PlayerId(1),
            controlled_since: timestamp,
            tapped: false,
            tap_state_epoch: timestamp,
            phased_out: false,
            damage: DamageState {
                marked: CheckedI64::ZERO,
                deathtouch_sources: Vec::new(),
                last_marked_at: None,
            },
            battlefield_timestamp: timestamp,
            last_declared_attacker_turn: None,
        }),
        7,
    );
    let source = object_in(&engine, None, ZoneKind::Battlefield, SUBJECT);
    let mut driver = Driver::new();
    driver.enter_main(&mut engine);
    assert_recipient_roots(&engine);
    driver.commit(
        &mut engine,
        PlayerId(1),
        MagicCommand::ActivateAbility {
            activation: AbilityActivation {
                source,
                ability_ordinal: 1,
            },
        },
    );
    assert_recipient_roots(&engine);
    driver.resolve(&mut engine);
    let returned = object_in(&engine, None, ZoneKind::Battlefield, SUBJECT);
    assert_ne!(source, returned);
    assert_eq!(
        engine
            .current_characteristics(returned)
            .unwrap()
            .power
            .unwrap()
            .get(),
        3
    );
    assert_recipient_roots(&engine);
}

#[test]
fn storm_captures_the_prior_cast_count() {
    let cards = format!(
        "{}\n{}",
        serde_json::json!({"oracle_id": SUBJECT, "name": "Storm Probe", "layout": "normal",
            "mana_cost": "{0}", "type_line": "Instant", "oracle_text": "You gain 3 life.\nStorm", "keywords": ["Storm"]}),
        serde_json::json!({"oracle_id": FILLER, "name": "Prior Probe", "layout": "normal",
            "mana_cost": "{0}", "type_line": "Instant", "oracle_text": "You gain 1 life."})
    );
    let pack = node_fixture_pack(&cards);
    let mut engine = engine_with_cardpack_and_opening(
        MatchId([118; 16]),
        pack,
        &[SUBJECT, FILLER, SUBJECT, FILLER],
        &[FILLER; 4],
        4,
    );
    let mut driver = Driver::new();
    driver.enter_main(&mut engine);
    let filler = object_in(&engine, Some(PlayerId(1)), ZoneKind::Hand, FILLER);
    driver.commit(
        &mut engine,
        PlayerId(1),
        MagicCommand::CastSpell { object: filler },
    );
    driver.resolve(&mut engine);
    let spell = object_in(&engine, Some(PlayerId(1)), ZoneKind::Hand, SUBJECT);
    driver.commit(
        &mut engine,
        PlayerId(1),
        MagicCommand::CastSpell { object: spell },
    );
    let trigger = *engine.stack_objects().last().unwrap();
    let ObjectRole::StackAbility(ability) = &engine.state.objects().get(trigger).unwrap().role
    else {
        panic!("storm trigger");
    };
    assert!(
        matches!(ability.captured.last(), Some(TypedValue::Integer(value)) if value.get() == 1)
    );
    assert_recipient_roots(&engine);
    driver.pass_window(&mut engine);
    assert_eq!(engine.stack_objects().len(), 2);
    while !engine.stack_objects().is_empty() {
        driver.resolve(&mut engine);
    }
    assert_eq!(engine.player(PlayerId(1)).unwrap().life.get(), 27);
    assert_recipient_roots(&engine);
}

#[test]
fn modular_entry_program_puts_counters_on_the_new_permanent() {
    let cards = format!(
        "{}\n{}",
        serde_json::json!({"oracle_id": SUBJECT, "name": "Modular Probe", "layout": "normal",
            "mana_cost": "{0}", "type_line": "Artifact Creature — Construct", "power": "0", "toughness": "0",
            "oracle_text": "Modular 2", "keywords": ["Modular"]}),
        serde_json::json!({"oracle_id": FILLER, "name": "Filler Probe", "layout": "normal",
            "mana_cost": "{0}", "type_line": "Instant", "oracle_text": "You gain 1 life."})
    );
    let pack = node_fixture_pack(&cards);
    let mut engine = engine_with_cardpack_and_opening(
        MatchId([119; 16]),
        pack,
        &[SUBJECT; 40],
        &[FILLER; 40],
        1,
    );
    let mut driver = Driver::new();
    driver.enter_main(&mut engine);
    let spell = object_in(&engine, Some(PlayerId(1)), ZoneKind::Hand, SUBJECT);
    driver.commit(
        &mut engine,
        PlayerId(1),
        MagicCommand::CastSpell { object: spell },
    );
    driver.resolve(&mut engine);
    let permanent = object_in(&engine, None, ZoneKind::Battlefield, SUBJECT);
    let current = engine.current_characteristics(permanent).unwrap();
    assert_eq!(current.power.unwrap().get(), 2);
    assert_eq!(current.toughness.unwrap().get(), 2);
    assert_recipient_roots(&engine);
}

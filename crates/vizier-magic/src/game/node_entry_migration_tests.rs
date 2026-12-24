//! Entry counter programs retain their later activation costs (rules 614.1c, 602.2).
use super::test_support::{
    Driver, assert_recipient_roots, engine_with_cardpack_and_opening, move_to_zone,
    node_fixture_pack, object_in,
};
use crate::state::{DamageState, ObjectRole, PermanentState, ZoneKind};
use crate::{AbilityActivation, MagicCommand, MagicOutcome, Target};
use vizier_core::{CheckedI64, MatchId, PlayerId};

const RELIC: &str = "00000000-0000-4000-8000-00000000f811";
const BEAR: &str = "00000000-0000-4000-8000-00000000f812";

#[test]
fn entry_counters_pay_a_later_tap_and_remove_counter_cost() {
    let relic = serde_json::json!({"oracle_id": RELIC, "name": "Entry Relic", "layout": "normal", "mana_cost": "{0}", "type_line": "Artifact", "oracle_text": "This artifact enters with three charge counters on it.\n{T}, Remove a charge counter from this artifact: Tap target artifact or creature."});
    let bear = serde_json::json!({"oracle_id": BEAR, "name": "Entry Target", "layout": "normal", "mana_cost": "{0}", "type_line": "Creature — Bear", "power": "2", "toughness": "2", "oracle_text": ""});
    let pack = node_fixture_pack(&format!("{relic}\n{bear}"));
    let mut engine =
        engine_with_cardpack_and_opening(MatchId([121; 16]), pack, &[RELIC; 40], &[BEAR; 40], 1);
    let bear = object_in(&engine, Some(PlayerId(2)), ZoneKind::Hand, BEAR);
    let timestamp = engine.state.next_timestamp;
    move_to_zone(
        &mut engine,
        bear,
        ZoneKind::Battlefield,
        None,
        ObjectRole::Permanent(PermanentState {
            base_controller: PlayerId(2),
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
    let bear = object_in(&engine, None, ZoneKind::Battlefield, BEAR);
    let mut driver = Driver::new();
    driver.enter_main(&mut engine);
    let card = object_in(&engine, Some(PlayerId(1)), ZoneKind::Hand, RELIC);
    driver.commit(
        &mut engine,
        PlayerId(1),
        MagicCommand::CastSpell { object: card },
    );
    driver.resolve(&mut engine);
    let source = object_in(&engine, None, ZoneKind::Battlefield, RELIC);
    assert_eq!(
        engine.state.objects().get(source).unwrap().counters[&super::CHARGE_COUNTER].get(),
        3
    );
    assert_recipient_roots(&engine);
    let command = MagicCommand::ActivateAbility {
        activation: AbilityActivation {
            source,
            ability_ordinal: 1,
        },
    };
    let MagicOutcome::Suspended(decision) =
        driver.submit(&mut engine, PlayerId(1), command, String::new())
    else {
        panic!("target decision")
    };
    driver.commit(
        &mut engine,
        PlayerId(1),
        decision.choose_single(Target::Object(bear)).unwrap(),
    );
    assert_eq!(
        engine.state.objects().get(source).unwrap().counters[&super::CHARGE_COUNTER].get(),
        2
    );
    assert!(
        matches!(&engine.state.objects().get(source).unwrap().role, ObjectRole::Permanent(permanent) if permanent.tapped)
    );
    assert_recipient_roots(&engine);
    driver.resolve(&mut engine);
    assert!(
        matches!(&engine.state.objects().get(bear).unwrap().role, ObjectRole::Permanent(permanent) if permanent.tapped)
    );
    assert_recipient_roots(&engine);
}

#[test]
fn entry_choice_has_the_full_creature_type_domain() {
    let choice = serde_json::json!({"oracle_id": RELIC, "name": "Entry Choice", "layout": "normal", "mana_cost": "{0}", "type_line": "Enchantment", "oracle_text": "As this enchantment enters, choose a creature type."});
    let filler = serde_json::json!({"oracle_id": BEAR, "name": "Entry Filler", "layout": "normal", "mana_cost": "{0}", "type_line": "Creature — Bear", "power": "2", "toughness": "2", "oracle_text": ""});
    let pack = node_fixture_pack(&format!("{choice}\n{filler}"));
    let elf = pack
        .catalog()
        .registries
        .subtypes
        .id_for("Elf")
        .expect("full choice vocabulary");
    let mut engine =
        engine_with_cardpack_and_opening(MatchId([122; 16]), pack, &[RELIC; 40], &[BEAR; 40], 1);
    let mut driver = Driver::new();
    driver.enter_main(&mut engine);
    let card = object_in(&engine, Some(PlayerId(1)), ZoneKind::Hand, RELIC);
    driver.commit(
        &mut engine,
        PlayerId(1),
        MagicCommand::CastSpell { object: card },
    );
    let _ = driver.pass_holder(&mut engine);
    let MagicOutcome::SuspendedModes(decision) = driver.pass_holder(&mut engine) else {
        panic!("creature type decision")
    };
    driver.commit(
        &mut engine,
        PlayerId(1),
        decision
            .choose_modes(vec![crate::state::ModeId(elf.index() + 1)])
            .unwrap(),
    );
    let permanent = object_in(&engine, None, ZoneKind::Battlefield, RELIC);
    assert!(
        engine
            .state
            .objects()
            .get(permanent)
            .unwrap()
            .designations
            .iter()
            .any(
                |value| value.kind == crate::state::CHOSEN_CREATURE_TYPE_DESIGNATION
                    && value.value == crate::state::TypedValue::CreatureType(elf)
            )
    );
    assert_recipient_roots(&engine);
}

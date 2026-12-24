//! Node-lowered rule changes act in play: a permanent that does not untap
//! (rule 502.3), an attacker that must attack (rule 508.1d), a blocker
//! prohibition (rule 509.1b) and a static bonus that follows a condition
//! of the graveyard (rule 611.3).

use super::test_support::{
    BEARS, Driver, FOREST, declare_attack, move_to_zone, oracle_fixture_pack,
    setup_battlefield_with_pack,
};
use crate::MagicEngine;
use crate::state::{ObjectRole, ZoneKind};
use crate::{BlockAssignment, CommandRejection, MagicCommand};
use vizier_core::{MatchId, ObjectId, PlayerId};

const PROBE: &str = "00000000-0000-4000-8000-00000000b301";
const ARTIFACT: &str = "00000000-0000-4000-8000-00000000b302";
const INSTANT: &str = "00000000-0000-4000-8000-00000000b303";
const SPELL: &str = "00000000-0000-4000-8000-00000000b304";

fn pack(text: &str) -> crate::CardPack {
    let probe = serde_json::json!({
        "oracle_id": PROBE, "name": "Rule Probe", "layout": "normal",
        "mana_cost": "{0}", "type_line": "Creature — Elf", "oracle_text": text,
        "power": "2", "toughness": "2", "keywords": [],
    });
    let artifact = serde_json::json!({
        "oracle_id": ARTIFACT, "name": "Rule Trinket", "layout": "normal",
        "mana_cost": "{1}", "type_line": "Artifact", "oracle_text": "{T}: Add {C}.", "keywords": [],
        "produced_mana": ["C"],
    });
    let instant = serde_json::json!({
        "oracle_id": INSTANT, "name": "Rule Flash", "layout": "normal",
        "mana_cost": "{1}", "type_line": "Instant", "oracle_text": "You gain 1 life.", "keywords": [],
    });
    let spell = serde_json::json!({
        "oracle_id": SPELL, "name": "Rule Snare", "layout": "normal",
        "mana_cost": "{0}", "type_line": "Instant",
        "oracle_text": "Target creature can't block this turn.", "keywords": [],
    });
    let bears = super::test_support::CARDS
        .lines()
        .find(|line| line.contains(BEARS))
        .expect("bears");
    let forest = super::test_support::CARDS
        .lines()
        .find(|line| line.contains(FOREST))
        .expect("forest");
    oracle_fixture_pack(&format!(
        "{probe}\n{artifact}\n{instant}\n{spell}\n{bears}\n{forest}"
    ))
}

fn setup(
    id: u8,
    text: &str,
    first: &[&'static str],
    second: &[&'static str],
) -> (MagicEngine, Driver, Vec<ObjectId>, Vec<ObjectId>) {
    let (engine, _, driver, first, second) =
        setup_battlefield_with_pack(MatchId([id; 16]), pack(text), first, second);
    (engine, driver, first, second)
}

fn tapped(engine: &MagicEngine, object: ObjectId) -> bool {
    let ObjectRole::Permanent(permanent) =
        &engine.state.objects().get(object).expect("object").role
    else {
        panic!("permanent")
    };
    permanent.tapped
}

/// A creature that does not untap stays tapped through its controller's
/// next untap step, while another creature untaps.
#[test]
fn a_creature_that_does_not_untap_is_held_in_the_untap_step() {
    let (mut engine, mut driver, probes, _) = setup(
        1,
        "This creature doesn't untap during your untap step.",
        &[PROBE, BEARS],
        &[BEARS],
    );
    driver.enter_attack_declaration(&mut engine);
    driver.commit(
        &mut engine,
        PlayerId(1),
        MagicCommand::DeclareAttackers {
            attacker_defenders: Vec::new(),
            attackers: probes.clone(),
            defender: PlayerId(2),
            bands: Vec::new(),
        },
    );
    driver.pass_window(&mut engine);
    assert!(tapped(&engine, probes[0]) && tapped(&engine, probes[1]));
    driver.finish_turn(&mut engine);
    driver.finish_turn(&mut engine);
    assert_eq!(engine.active_player(), Some(PlayerId(1)));
    assert!(tapped(&engine, probes[0]));
    assert!(!tapped(&engine, probes[1]));
}

/// A creature that must attack: a declaration that leaves it out is
/// rejected, and one that includes it is legal.
#[test]
fn a_creature_that_must_attack_cannot_be_left_out_of_the_declaration() {
    let (mut engine, mut driver, probes, _) = setup(
        2,
        "This creature attacks each combat if able.",
        &[PROBE],
        &[BEARS],
    );
    driver.enter_attack_declaration(&mut engine);
    driver.rejected(
        &mut engine,
        PlayerId(1),
        MagicCommand::DeclareAttackers {
            attacker_defenders: Vec::new(),
            attackers: Vec::new(),
            defender: PlayerId(2),
            bands: Vec::new(),
        },
        CommandRejection::IllegalAttacker,
    );
    driver.commit(
        &mut engine,
        PlayerId(1),
        MagicCommand::DeclareAttackers {
            attacker_defenders: Vec::new(),
            attackers: vec![probes[0]],
            defender: PlayerId(2),
            bands: Vec::new(),
        },
    );
}

/// A blocker prohibition rejects a declared block that it forbids and
/// leaves a block it permits.
#[test]
fn a_blocker_prohibition_rejects_a_declared_block() {
    let (mut engine, mut driver, attackers, blockers) = setup(
        3,
        "This creature can't block creatures with power 2 or greater.",
        &[BEARS],
        &[PROBE],
    );
    declare_attack(&mut engine, &mut driver, attackers[0]);
    driver.rejected(
        &mut engine,
        PlayerId(2),
        MagicCommand::DeclareBlockers {
            blocks: vec![BlockAssignment {
                blocker: blockers[0],
                attacker: attackers[0],
            }],
        },
        CommandRejection::IllegalBlocker,
    );
}

/// A delirium bonus is off with three card types among the graveyard and
/// on with the fourth.
#[test]
fn a_delirium_bonus_turns_on_with_the_fourth_card_type() {
    let (mut engine, _driver, probes, _) = setup(
        4,
        "Delirium — This creature gets +1/+1 as long as there are four or more card types among cards in your graveyard.",
        &[PROBE, ARTIFACT, INSTANT, BEARS, FOREST],
        &[BEARS],
    );
    let size = |engine: &MagicEngine| {
        let current = engine.current_characteristics(probes[0]).expect("creature");
        (
            current.power.expect("power").get(),
            current.toughness.expect("toughness").get(),
        )
    };
    assert_eq!(size(&engine), (2, 2));
    // Artifact, instant and creature make three types.
    let move_card = |engine: &mut MagicEngine, object: ObjectId, command: u64| {
        move_to_zone(
            engine,
            object,
            ZoneKind::Graveyard,
            Some(PlayerId(1)),
            ObjectRole::ZoneCard,
            command,
        );
    };
    for (index, object) in probes[1..4].iter().enumerate() {
        move_card(&mut engine, *object, 100 + index as u64);
    }
    assert_eq!(size(&engine), (2, 2));
    // A land is the fourth type.
    move_card(&mut engine, probes[4], 200);
    assert_eq!(size(&engine), (3, 3));
}

/// A spell that says a creature can't block this turn stops its declared
/// block that turn only (rule 611.2a): the creature blocks the next time.
#[test]
fn a_cant_block_spell_lasts_the_turn() {
    let (mut engine, mut driver, first, second) = setup(5, "", &[BEARS, SPELL], &[BEARS]);
    let (attacker, spell, blocker) = (first[0], first[1], second[0]);
    move_to_zone(
        &mut engine,
        spell,
        ZoneKind::Hand,
        Some(PlayerId(1)),
        ObjectRole::ZoneCard,
        300,
    );
    let spell = super::test_support::object_in(&engine, Some(PlayerId(1)), ZoneKind::Hand, SPELL);
    driver.cast_target(
        &mut engine,
        PlayerId(1),
        spell,
        crate::Target::Object(blocker),
    );
    driver.pass_window(&mut engine);
    declare_attack(&mut engine, &mut driver, attacker);
    let block = MagicCommand::DeclareBlockers {
        blocks: vec![BlockAssignment { blocker, attacker }],
    };
    driver.rejected(
        &mut engine,
        PlayerId(2),
        block.clone(),
        CommandRejection::IllegalBlocker,
    );
    driver.commit(
        &mut engine,
        PlayerId(2),
        MagicCommand::DeclareBlockers { blocks: Vec::new() },
    );
    driver.finish_turn(&mut engine);
    driver.finish_turn(&mut engine);
    assert_eq!(engine.active_player(), Some(PlayerId(1)));
    driver.enter_main(&mut engine);
    declare_attack(&mut engine, &mut driver, attacker);
    driver.commit(&mut engine, PlayerId(2), block);
}

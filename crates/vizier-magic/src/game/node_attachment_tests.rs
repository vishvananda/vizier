//! Node-lowered attachments: Equip attaches its Equipment to a creature
//! its controller controls, at sorcery speed (rule 702.6a), an ability a
//! static ability grants belongs to the permanent the Equipment is
//! attached to and leaves with the Equipment (rules 113.3 and 613.1f), and
//! an ability that names the host reads the permanent its source is
//! attached to, as it last existed when the source has left (rules 301.5,
//! 303.4 and 608.2h). Each test loads cards node lowering compiled and
//! plays them through the engine.

use super::test_support::Driver;
use crate::state::{ObjectRole, ZoneKind};
use crate::{
    AbilityActivation, CardPack, MagicCommand, MagicEngine, MagicOutcome, PuzzleCard, PuzzleSetup,
    Target,
};
use vizier_core::{MatchId, ObjectId, PlayerId};

const PLAYER: PlayerId = PlayerId(1);
const OPPONENT: PlayerId = PlayerId(2);
const GEAR: &str = "Generic Node Gear";
const BEAR: &str = "Generic Node Bear";

/// The first player's main phase. The first player controls the gear and
/// two bears, unattached; the second controls a bear. The libraries hold
/// bears.
fn game(seed: u8, type_line: &str, text: &str) -> (MagicEngine, Driver) {
    let zone = if type_line.ends_with("Aura") {
        ZoneKind::Hand
    } else {
        ZoneKind::Battlefield
    };
    let card = |suffix: &str, name: &str, type_line: &str, text: &str| {
        let mut card = serde_json::json!({
            "oracle_id": format!("00000000-0000-4000-8000-0000000{suffix}"), "name": name,
            "layout": "normal", "mana_cost": "{0}", "type_line": type_line,
            "oracle_text": text,
        });
        if type_line.starts_with("Creature") {
            card["power"] = "2".into();
            card["toughness"] = "2".into();
        }
        if type_line.ends_with("Aura") {
            card["keywords"] = serde_json::json!(["Enchant"]);
        }
        if text.contains("Equip") {
            card["keywords"] = serde_json::json!(["Equip"]);
        }
        card.to_string()
    };
    let lines = [
        card("0a401", GEAR, type_line, text),
        card("0a402", BEAR, "Creature — Bear", ""),
    ]
    .join("\n");
    let pack = CardPack::from_json_lines(&lines).expect("pack");
    let id = |name| pack.id_for_name(name).expect("definition");
    let place = |definition, owner, zone| PuzzleCard {
        definition,
        owner,
        zone,
        tapped: false,
        plus_one_counters: 0,
        attached_to: None,
    };
    let mut cards = vec![
        place(id(BEAR), PLAYER, ZoneKind::Battlefield),
        place(id(BEAR), PLAYER, ZoneKind::Battlefield),
        place(id(BEAR), OPPONENT, ZoneKind::Battlefield),
        place(id(GEAR), PLAYER, zone),
    ];
    for owner in [PLAYER, OPPONENT] {
        for _ in 0..3 {
            cards.push(place(id(BEAR), owner, ZoneKind::Library));
        }
    }
    let mut engine = MagicEngine::new_puzzle(
        MatchId([seed; 16]),
        [seed; 32],
        pack,
        &PuzzleSetup {
            life: [20, 20],
            cards,
        },
    )
    .expect("puzzle");
    let mut driver = Driver::new();
    driver.enter_main(&mut engine);
    (engine, driver)
}

fn battlefield(engine: &MagicEngine) -> Vec<ObjectId> {
    engine
        .objects_in(engine.location(ZoneKind::Battlefield, None))
        .to_vec()
}

fn gear(engine: &MagicEngine) -> ObjectId {
    let definition = engine.pack.id_for_name(GEAR).expect("definition");
    battlefield(engine)
        .into_iter()
        .find(|object| engine.card_definition(*object) == Some(definition))
        .expect("gear")
}

/// The bears `player` controls, in a stable order.
fn bears(engine: &MagicEngine, player: PlayerId) -> Vec<ObjectId> {
    let definition = engine.pack.id_for_name(BEAR).expect("definition");
    let mut bears: Vec<_> = battlefield(engine)
        .into_iter()
        .filter(|object| {
            engine.card_definition(*object) == Some(definition)
                && engine
                    .current_characteristics(*object)
                    .is_ok_and(|current| current.controller == Some(player))
        })
        .collect();
    bears.sort_unstable();
    bears
}

fn power(engine: &MagicEngine, object: ObjectId) -> i64 {
    engine
        .current_characteristics(object)
        .expect("creature")
        .power
        .expect("power")
        .get()
}

fn tapped(engine: &MagicEngine, object: ObjectId) -> bool {
    matches!(
        &engine.state.objects().get(object).expect("object").role,
        ObjectRole::Permanent(permanent) if permanent.tapped
    )
}

fn life(engine: &MagicEngine, player: PlayerId) -> i64 {
    engine.player(player).expect("player").life.get()
}

fn activate(source: ObjectId, ability_ordinal: u32) -> MagicCommand {
    MagicCommand::ActivateAbility {
        activation: AbilityActivation {
            source,
            ability_ordinal,
        },
    }
}

/// Activate Equip (the Equipment's ability `ordinal`) targeting `host` and
/// let it resolve.
fn equip(engine: &mut MagicEngine, driver: &mut Driver, ordinal: u32, host: ObjectId) {
    let MagicOutcome::Suspended(decision) = driver.submit(
        engine,
        PLAYER,
        activate(gear(engine), ordinal),
        String::new(),
    ) else {
        panic!("target decision");
    };
    let choice = decision
        .choose_single(Target::Object(host))
        .expect("legal equip target");
    driver.commit(engine, PLAYER, choice);
    driver.resolve(engine);
}

/// Equip moves the Equipment onto the chosen creature, whose bonus it
/// grants, and off the creature it was on. Equip is refused at instant
/// speed and onto a creature its controller does not control.
#[test]
fn equip_moves_the_equipment_and_grants_its_bonus() {
    let (mut engine, mut driver) = game(
        41,
        "Artifact — Equipment",
        "Equipped creature gets +2/+0.\nEquip {0}",
    );
    let [first, second] = bears(&engine, PLAYER)[..] else {
        panic!("two bears");
    };
    assert_eq!(engine.rules_query().attached_object(gear(&engine)), None);
    equip(&mut engine, &mut driver, 1, first);
    assert_eq!(
        engine.rules_query().attached_object(gear(&engine)),
        Some(first)
    );
    assert_eq!((power(&engine, first), power(&engine, second)), (4, 2));
    equip(&mut engine, &mut driver, 1, second);
    assert_eq!(
        engine.rules_query().attached_object(gear(&engine)),
        Some(second)
    );
    assert_eq!((power(&engine, first), power(&engine, second)), (2, 4));
    // The opponent's creature is not a legal target.
    let opposing = bears(&engine, OPPONENT)[0];
    let gear = gear(&engine);
    let MagicOutcome::Suspended(decision) =
        driver.submit(&mut engine, PLAYER, activate(gear, 1), String::new())
    else {
        panic!("target decision");
    };
    assert!(decision.choose_single(Target::Object(opposing)).is_none());
}

/// A granted activated ability is the host's: it pays and resolves as the
/// host's ability, and it leaves with the Equipment.
#[test]
fn a_granted_ability_belongs_to_the_host_and_leaves_with_the_equipment() {
    let (mut engine, mut driver) = game(
        42,
        "Artifact — Equipment",
        "Equipped creature has \"{T}: You gain 3 life.\"\nEquip {0}",
    );
    let [first, second] = bears(&engine, PLAYER)[..] else {
        panic!("two bears");
    };
    equip(&mut engine, &mut driver, 1, first);
    let granted = 0;
    driver.commit(&mut engine, PLAYER, activate(first, granted));
    assert!(tapped(&engine, first));
    driver.resolve(&mut engine);
    assert_eq!(life(&engine, PLAYER), 23);
    // The other creature has no such ability.
    let outcome = driver.submit(
        &mut engine,
        PLAYER,
        activate(second, granted),
        String::new(),
    );
    assert!(matches!(outcome, MagicOutcome::Rejected(_)), "{outcome:?}");
    driver.next_command += 1;
    // Moving the Equipment takes the ability from the first creature.
    equip(&mut engine, &mut driver, 1, second);
    let outcome = driver.submit(&mut engine, PLAYER, activate(first, granted), String::new());
    assert!(matches!(outcome, MagicOutcome::Rejected(_)), "{outcome:?}");
    driver.next_command += 1;
    driver.commit(&mut engine, PLAYER, activate(second, granted));
    driver.resolve(&mut engine);
    assert_eq!(life(&engine, PLAYER), 26);
}

/// An ability that names the host reads the permanent its source is
/// attached to. When the source is sacrificed as a cost, the ability reads
/// the host the source had as it left (rule 608.2h).
#[test]
fn an_attached_host_ability_reads_the_last_known_host() {
    let (mut engine, mut driver) = game(
        43,
        "Artifact — Equipment",
        "Sacrifice this Equipment: Equipped creature gets +2/+2 until end of turn.\nEquip {0}",
    );
    let [first, second] = bears(&engine, PLAYER)[..] else {
        panic!("two bears");
    };
    equip(&mut engine, &mut driver, 1, first);
    let gear = gear(&engine);
    driver.commit(&mut engine, PLAYER, activate(gear, 0));
    assert_eq!(engine.rules_query().attached_object(gear), None);
    driver.resolve(&mut engine);
    assert_eq!((power(&engine, first), power(&engine, second)), (4, 2));
}

/// An Aura's trigger that names its host taps the creature it entered
/// attached to.
#[test]
fn an_aura_trigger_taps_the_creature_it_is_attached_to() {
    let (mut engine, mut driver) = game(
        44,
        "Enchantment — Aura",
        "Enchant creature\nWhen this Aura enters, tap enchanted creature.",
    );
    let [first, _] = bears(&engine, PLAYER)[..] else {
        panic!("two bears");
    };
    let hand = named(&engine, ZoneKind::Hand);
    let MagicOutcome::Suspended(decision) = driver.submit(
        &mut engine,
        PLAYER,
        MagicCommand::CastSpell { object: hand },
        String::new(),
    ) else {
        panic!("target decision");
    };
    let choice = decision
        .choose_single(Target::Object(first))
        .expect("legal target");
    driver.commit(&mut engine, PLAYER, choice);
    for _ in 0..2 {
        driver.pass_holder(&mut engine);
    }
    driver.resolve(&mut engine);
    assert!(tapped(&engine, first));
}

fn named(engine: &MagicEngine, zone: ZoneKind) -> ObjectId {
    let definition = engine.pack.id_for_name(GEAR).expect("definition");
    engine
        .objects_in(engine.location(zone, Some(PLAYER)))
        .iter()
        .copied()
        .find(|object| engine.card_definition(*object) == Some(definition))
        .expect("gear in zone")
}

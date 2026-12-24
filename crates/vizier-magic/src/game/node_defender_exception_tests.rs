//! Ignoring Defender leaves all other attack requirements in force.
use super::test_support::{
    Driver, assert_recipient_roots, move_to_zone, node_fixture_pack, object_in,
};
use crate::state::{ObjectRole, ZoneKind};
use crate::{
    AbilityActivation, CommandRejection, MagicCommand, MagicEngine, PuzzleCard, PuzzleSetup, Target,
};
use vizier_core::{MatchId, ObjectId, PlayerId};
const A: PlayerId = PlayerId(1);
const B: PlayerId = PlayerId(2);
const SPELL: &str = "00000000-0000-4000-8000-00000000cb91";
const WALL: &str = "00000000-0000-4000-8000-00000000cb92";
const OTHER: &str = "00000000-0000-4000-8000-00000000cb93";
const RESTRICTED: &str = "00000000-0000-4000-8000-00000000cb94";
const ALLY: &str = "00000000-0000-4000-8000-00000000cb95";
const SOURCE: &str = "00000000-0000-4000-8000-00000000cb96";

fn pack() -> crate::CardPack {
    let text = format!(
        concat!(
            r#"{{"oracle_id":"{}","name":"Defender Exception Witness","layout":"normal","mana_cost":"{{0}}","type_line":"Instant","oracle_text":"Target creature can attack this turn as though it didn't have defender."}}"#,
            "\n",
            r#"{{"oracle_id":"{}","name":"Wall Witness","layout":"normal","mana_cost":"{{0}}","type_line":"Creature — Wall","power":"1","toughness":"4","oracle_text":"Defender","keywords":["Defender"]}}"#,
            "\n",
            r#"{{"oracle_id":"{}","name":"Other Wall Witness","layout":"normal","mana_cost":"{{0}}","type_line":"Creature — Wall","power":"1","toughness":"4","oracle_text":"Defender","keywords":["Defender"]}}"#,
            "\n",
            r#"{{"oracle_id":"{}","name":"Restricted Wall Witness","layout":"normal","mana_cost":"{{0}}","type_line":"Creature — Wall","power":"1","toughness":"4","oracle_text":"Defender\nThis creature can't attack alone.","keywords":["Defender"]}}"#,
            "\n",
            r#"{{"oracle_id":"{}","name":"Ally Witness","layout":"normal","type_line":"Creature — Bear","power":"1","toughness":"4","oracle_text":""}}"#,
            "\n",
            r#"{{"oracle_id":"{}","name":"Departed Wall Witness","layout":"normal","type_line":"Creature — Wall","power":"1","toughness":"4","oracle_text":"Defender\n{{0}}: This creature can attack this turn as though it didn't have defender. You gain 1 life.","keywords":["Defender"]}}"#
        ),
        SPELL, WALL, OTHER, RESTRICTED, ALLY, SOURCE
    );
    node_fixture_pack(&text)
}

fn setup(
    target: &'static str,
    owner: PlayerId,
    zone: ZoneKind,
    other: Option<&'static str>,
) -> (MagicEngine, Driver, ObjectId) {
    let pack = pack();
    let place = |id, owner, zone| PuzzleCard {
        definition: pack.id_for_oracle(id).unwrap(),
        owner,
        zone,
        tapped: false,
        plus_one_counters: 0,
        attached_to: None,
    };
    let mut cards = vec![
        place(SPELL, A, ZoneKind::Hand),
        place(target, owner, zone),
        place(ALLY, A, ZoneKind::Library),
        place(ALLY, B, ZoneKind::Library),
        place(OTHER, B, ZoneKind::Battlefield),
    ];
    if let Some(other) = other {
        cards.push(place(other, A, ZoneKind::Battlefield));
    }
    let mut engine = MagicEngine::new_puzzle(
        MatchId([106; 16]),
        [106; 32],
        pack,
        &PuzzleSetup {
            life: [20, 20],
            cards,
        },
    )
    .unwrap();
    let mut driver = Driver::new();
    driver.enter_main(&mut engine);
    let target = object_in(
        &engine,
        if zone == ZoneKind::Battlefield {
            None
        } else {
            Some(owner)
        },
        zone,
        target,
    );
    (engine, driver, target)
}

fn grant(engine: &mut MagicEngine, driver: &mut Driver, target: ObjectId) {
    let spell = object_in(engine, Some(A), ZoneKind::Hand, SPELL);
    driver.cast_target(engine, A, spell, Target::Object(target));
    driver.resolve(engine);
    driver.checkpoint(engine);
    assert_recipient_roots(engine);
}

fn attack(attackers: Vec<ObjectId>, defender: PlayerId) -> MagicCommand {
    MagicCommand::DeclareAttackers {
        attacker_defenders: Vec::new(),
        attackers,
        defender,
        bands: Vec::new(),
    }
}

#[test]
fn target_can_attack_without_removing_defender_or_affecting_another_creature() {
    let (mut engine, mut driver, wall) = setup(WALL, A, ZoneKind::Battlefield, Some(OTHER));
    let other = object_in(&engine, None, ZoneKind::Battlefield, OTHER);
    grant(&mut engine, &mut driver, wall);
    assert!(engine.object_has_keyword(wall, "Defender"));
    driver.enter_attack_declaration(&mut engine);
    driver.rejected(
        &mut engine,
        A,
        attack(vec![other], B),
        CommandRejection::IllegalAttacker,
    );
    driver.commit(&mut engine, A, attack(vec![wall], B));
    driver.checkpoint(&engine);
    assert_recipient_roots(&engine);
}

#[test]
fn exception_does_not_bypass_another_attack_restriction() {
    let (mut engine, mut driver, wall) = setup(RESTRICTED, A, ZoneKind::Battlefield, Some(ALLY));
    let ally = object_in(&engine, None, ZoneKind::Battlefield, ALLY);
    grant(&mut engine, &mut driver, wall);
    driver.enter_attack_declaration(&mut engine);
    driver.rejected(
        &mut engine,
        A,
        attack(vec![wall], B),
        CommandRejection::IllegalAttacker,
    );
    driver.commit(&mut engine, A, attack(vec![wall, ally], B));
    driver.checkpoint(&engine);
    assert_recipient_roots(&engine);
}

#[test]
fn exception_does_not_grant_haste_and_expires() {
    let (mut engine, mut driver, wall) = setup(WALL, A, ZoneKind::Hand, None);
    driver.commit(&mut engine, A, MagicCommand::CastSpell { object: wall });
    driver.resolve(&mut engine);
    let wall = object_in(&engine, None, ZoneKind::Battlefield, WALL);
    grant(&mut engine, &mut driver, wall);
    driver.enter_attack_declaration(&mut engine);
    driver.rejected(
        &mut engine,
        A,
        attack(vec![wall], B),
        CommandRejection::IllegalAttacker,
    );
    driver.commit(&mut engine, A, attack(Vec::new(), B));
    driver.checkpoint(&engine);
    assert_recipient_roots(&engine);

    let (mut engine, mut driver, wall) = setup(WALL, B, ZoneKind::Battlefield, None);
    grant(&mut engine, &mut driver, wall);
    driver.finish_turn(&mut engine);
    driver.enter_main(&mut engine);
    driver.enter_attack_declaration(&mut engine);
    driver.rejected(
        &mut engine,
        B,
        attack(vec![wall], A),
        CommandRejection::IllegalAttacker,
    );
    driver.commit(&mut engine, B, attack(Vec::new(), A));
    driver.checkpoint(&engine);
    assert_recipient_roots(&engine);
}

#[test]
fn departed_exception_source_does_not_skip_later_instructions() {
    let (mut engine, mut driver, source) = setup(SOURCE, A, ZoneKind::Battlefield, None);
    driver.commit(
        &mut engine,
        A,
        MagicCommand::ActivateAbility {
            activation: AbilityActivation {
                source,
                ability_ordinal: 1,
            },
        },
    );
    let command = driver.next_command;
    move_to_zone(
        &mut engine,
        source,
        ZoneKind::Graveyard,
        Some(A),
        ObjectRole::ZoneCard,
        command,
    );
    driver.next_command += 1;
    driver.resolve(&mut engine);
    assert_eq!(engine.player(A).unwrap().life.get(), 21);
    driver.checkpoint(&engine);
    assert_recipient_roots(&engine);
}

#[test]
fn activated_source_can_attack_but_remains_blockable() {
    let (mut engine, mut driver, source) = setup(SOURCE, A, ZoneKind::Battlefield, None);
    let blocker = object_in(&engine, None, ZoneKind::Battlefield, OTHER);
    driver.commit(
        &mut engine,
        A,
        MagicCommand::ActivateAbility {
            activation: AbilityActivation {
                source,
                ability_ordinal: 1,
            },
        },
    );
    driver.resolve(&mut engine);
    assert_eq!(engine.player(A).unwrap().life.get(), 21);
    driver.enter_attack_declaration(&mut engine);
    driver.commit(&mut engine, A, attack(vec![source], B));
    driver.pass_window(&mut engine);
    driver.commit(
        &mut engine,
        B,
        MagicCommand::DeclareBlockers {
            blocks: vec![crate::BlockAssignment {
                blocker,
                attacker: source,
            }],
        },
    );
    driver.checkpoint(&engine);
    assert_recipient_roots(&engine);
}

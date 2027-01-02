//! Live interactions of a player Aura's type and base-PT layers.
use super::test_support::{Driver, node_fixture_pack, object_in};
use crate::state::{ObjectRole, ZoneKind};
use crate::{MagicCommand, MagicEngine, ManaAbilityActivation, PuzzleCard, PuzzleSetup, Target};
use vizier_core::{MatchId, ObjectId, PlayerId};

const A: PlayerId = PlayerId(1);
const B: PlayerId = PlayerId(2);
const CURSE: &str = "71de5f9a-73e4-4a93-b199-b280687f71eb";
const ZOMBIES: &str = "e0fefaf0-da20-4d58-8db7-019dba16c780";
const ISAMARU: &str = "cfb756dd-6fe1-430a-8f04-8b10cac62a86";
const PLAINS: &str = "bc71ebf6-2056-41f7-be35-b2e5c34afa99";
const ISLAND: &str = "b2c6aa39-2d2a-459c-a555-fb48ba993373";
const CONTROL: &str = "cd0d7141-46d2-4aa3-bc77-6b3b4513803e";
const WINGS: &str = "0bb2b3cc-d3e6-40e9-a5da-d589e8e8f0bd";

fn fixture(curse_name: &str, other: &str) -> (MagicEngine, Driver, ObjectId, ObjectId, ObjectId) {
    let curse = serde_json::json!({"oracle_id":CURSE,"name":curse_name,"layout":"normal","mana_cost":"{4}{W}","type_line":"Enchantment — Aura Curse","oracle_text":"Enchant player\nNonlegendary creatures enchanted player controls have base power and toughness 3/3 and lose all creature types.","keywords":["Enchant"]});
    let zombies = serde_json::json!({"oracle_id":ZOMBIES,"name":"Scathe Zombies","layout":"normal","mana_cost":"{2}{B}","type_line":"Creature — Zombie","oracle_text":"","power":"2","toughness":"2"});
    let isamaru = serde_json::json!({"oracle_id":ISAMARU,"name":"Isamaru, Hound of Konda","layout":"normal","mana_cost":"{W}","type_line":"Legendary Creature — Dog","oracle_text":"","power":"2","toughness":"2"});
    let plains = serde_json::json!({"oracle_id":PLAINS,"name":"Plains","layout":"normal","type_line":"Basic Land — Plains","oracle_text":"({T}: Add {W}.)","produced_mana":["W"]});
    let island = serde_json::json!({"oracle_id":ISLAND,"name":"Island","layout":"normal","type_line":"Basic Land — Island","oracle_text":"({T}: Add {U}.)","produced_mana":["U"]});
    let control = serde_json::json!({"oracle_id":CONTROL,"name":"Control Magic","layout":"normal","mana_cost":"{2}{U}{U}","type_line":"Enchantment — Aura","oracle_text":"Enchant creature\nYou control enchanted creature.","keywords":["Enchant"]});
    let wings = serde_json::json!({"oracle_id":WINGS,"name":"Wings of Velis Vel","layout":"normal","mana_cost":"{1}{U}","type_line":"Kindred Instant — Shapeshifter","oracle_text":"Changeling (This card is every creature type.)\nUntil end of turn, target creature has base power and toughness 4/4, gains all creature types, and gains flying.","keywords":["Changeling"]});
    let extra = if other == CONTROL { control } else { wings };
    let source = [curse, zombies, isamaru, plains, island, extra]
        .into_iter()
        .map(|v| v.to_string())
        .collect::<Vec<_>>()
        .join("\n");
    let pack = node_fixture_pack(&source);
    let card = |id, owner, zone| PuzzleCard {
        definition: pack.id_for_oracle(id).unwrap(),
        owner,
        zone,
        tapped: false,
        plus_one_counters: 0,
        attached_to: None,
    };
    let mut cards = vec![
        card(CURSE, A, ZoneKind::Hand),
        card(other, A, ZoneKind::Hand),
        card(ZOMBIES, A, ZoneKind::Battlefield),
        card(ZOMBIES, B, ZoneKind::Battlefield),
        card(ISAMARU, B, ZoneKind::Battlefield),
    ];
    cards.extend((0..5).map(|_| card(PLAINS, A, ZoneKind::Battlefield)));
    cards.extend((0..4).map(|_| card(ISLAND, A, ZoneKind::Battlefield)));
    for player in [A, B] {
        cards.extend((0..4).map(|_| card(PLAINS, player, ZoneKind::Library)));
    }
    let mut engine = MagicEngine::new_puzzle(
        MatchId([59; 16]),
        [59; 32],
        pack,
        &PuzzleSetup {
            life: [20, 20],
            cards,
        },
    )
    .unwrap();
    let mut driver = Driver::new();
    driver.enter_main(&mut engine);
    let zombie = |engine: &MagicEngine, owner| {
        let definition = engine.card_pack().id_for_oracle(ZOMBIES).unwrap();
        engine
            .objects_in(engine.location(ZoneKind::Battlefield, None))
            .iter()
            .copied()
            .find(|id| {
                engine.card_definition(*id) == Some(definition)
                    && engine.controller(*id) == Some(owner)
            })
            .unwrap()
    };
    let own = zombie(&engine, A);
    let theirs = zombie(&engine, B);
    let legend = object_in(&engine, None, ZoneKind::Battlefield, ISAMARU);
    (engine, driver, own, theirs, legend)
}

fn float_lands(engine: &mut MagicEngine, driver: &mut Driver, oracle: &str, count: usize) {
    let definition = engine.card_pack().id_for_oracle(oracle).unwrap();
    let lands = engine.objects_in(engine.location(ZoneKind::Battlefield, None)).iter().copied()
        .filter(|id| engine.card_definition(*id) == Some(definition) && engine.controller(*id) == Some(A))
        .filter(|id| matches!(&engine.state.objects().get(*id).unwrap().role, ObjectRole::Permanent(p) if !p.tapped))
        .take(count).collect::<Vec<_>>();
    assert_eq!(lands.len(), count);
    for source in lands {
        driver.commit(
            engine,
            A,
            MagicCommand::ActivateManaAbility {
                activation: ManaAbilityActivation {
                    source,
                    ability_ordinal: 0,
                    mana_kind: None,
                    sacrifice: None,
                    counters_removed: None,
                },
            },
        );
    }
}

fn cast_curse_for(engine: &mut MagicEngine, driver: &mut Driver, player: PlayerId) {
    float_lands(engine, driver, PLAINS, 5);
    let curse = object_in(engine, Some(A), ZoneKind::Hand, CURSE);
    driver.cast_target(engine, A, curse, Target::Player(player));
    driver.resolve(engine);
    assert!(
        engine
            .objects_in(engine.location(ZoneKind::Battlefield, None))
            .iter()
            .any(|id| engine.card_definition(*id) == engine.card_pack().id_for_oracle(CURSE))
    );
}

fn cast_curse(engine: &mut MagicEngine, driver: &mut Driver) {
    cast_curse_for(engine, driver, B);
}

fn assert_creature(
    engine: &MagicEngine,
    object: ObjectId,
    stats: (i64, i64),
    subtype: &str,
    present: bool,
) {
    let c = engine.current_characteristics(object).unwrap();
    assert_eq!((c.power.unwrap().get(), c.toughness.unwrap().get()), stats);
    let subtype = engine
        .card_pack()
        .catalog()
        .registries
        .subtypes
        .id_for(subtype)
        .unwrap();
    assert_eq!(c.type_line.subtypes.contains(&subtype), present);
}

#[test]
fn conformity_applies_both_layers_only_to_nonlegendary_creatures_of_enchanted_player_regardless_of_name()
 {
    for name in ["Curse of Conformity", "A Different Name"] {
        let (mut engine, mut driver, own, theirs, legend) = fixture(name, CONTROL);
        for object in [own, theirs] {
            assert_creature(&engine, object, (2, 2), "Zombie", true);
        }
        let creature_types = engine
            .current_characteristics(theirs)
            .unwrap()
            .type_line
            .card_types;
        let legend_supertypes = engine
            .current_characteristics(legend)
            .unwrap()
            .type_line
            .supertypes;
        cast_curse(&mut engine, &mut driver);
        assert_eq!(
            engine
                .current_characteristics(theirs)
                .unwrap()
                .type_line
                .card_types,
            creature_types
        );
        assert_eq!(
            engine
                .current_characteristics(legend)
                .unwrap()
                .type_line
                .supertypes,
            legend_supertypes
        );
        assert_creature(&engine, own, (2, 2), "Zombie", true);
        assert_creature(&engine, theirs, (3, 3), "Zombie", false);
        assert_creature(&engine, legend, (2, 2), "Dog", true);
        driver.checkpoint(&engine);
    }
}

#[test]
fn conformity_tracks_control_change_after_both_auras_resolve() {
    let (mut engine, mut driver, own, theirs, legend) = fixture("Curse of Conformity", CONTROL);
    cast_curse(&mut engine, &mut driver);
    assert_creature(&engine, theirs, (3, 3), "Zombie", false);
    float_lands(&mut engine, &mut driver, ISLAND, 4);
    let control = object_in(&engine, Some(A), ZoneKind::Hand, CONTROL);
    driver.cast_target(&mut engine, A, control, Target::Object(theirs));
    driver.resolve(&mut engine);
    assert_eq!(engine.controller(theirs), Some(A));
    assert_creature(&engine, theirs, (2, 2), "Zombie", true);
    assert_creature(&engine, own, (2, 2), "Zombie", true);
    assert_creature(&engine, legend, (2, 2), "Dog", true);
    driver.checkpoint(&engine);
}

#[test]
fn newer_type_and_base_pt_grant_overwrites_conformity_until_cleanup() {
    let (mut engine, mut driver, own, theirs, legend) = fixture("Curse of Conformity", WINGS);
    cast_curse(&mut engine, &mut driver);
    assert_creature(&engine, theirs, (3, 3), "Zombie", false);
    float_lands(&mut engine, &mut driver, ISLAND, 2);
    let wings = object_in(&engine, Some(A), ZoneKind::Hand, WINGS);
    driver.cast_target(&mut engine, A, wings, Target::Object(theirs));
    driver.resolve(&mut engine);
    // The later type and base-PT effects win their respective layers.
    assert_creature(&engine, theirs, (4, 4), "Zombie", true);
    assert_creature(&engine, theirs, (4, 4), "Dog", true);
    assert_creature(&engine, own, (2, 2), "Zombie", true);
    assert_creature(&engine, legend, (2, 2), "Dog", true);
    driver.checkpoint(&engine);
    driver.finish_turn(&mut engine);
    assert_creature(&engine, theirs, (3, 3), "Zombie", false);
}

#[test]
fn conformity_applies_when_control_moves_a_creature_to_the_enchanted_player() {
    let (mut engine, mut driver, own, theirs, legend) = fixture("Curse of Conformity", CONTROL);
    cast_curse_for(&mut engine, &mut driver, A);
    assert_creature(&engine, own, (3, 3), "Zombie", false);
    assert_creature(&engine, theirs, (2, 2), "Zombie", true);
    float_lands(&mut engine, &mut driver, ISLAND, 4);
    let control = object_in(&engine, Some(A), ZoneKind::Hand, CONTROL);
    driver.cast_target(&mut engine, A, control, Target::Object(theirs));
    driver.resolve(&mut engine);
    assert_eq!(engine.controller(theirs), Some(A));
    assert_creature(&engine, theirs, (3, 3), "Zombie", false);
    assert_creature(&engine, own, (3, 3), "Zombie", false);
    assert_creature(&engine, legend, (2, 2), "Dog", true);
    driver.checkpoint(&engine);
}

#[test]
fn newer_conformity_overwrites_an_earlier_type_grant_and_base_pt() {
    let (mut engine, mut driver, _, theirs, _) = fixture("Curse of Conformity", WINGS);
    float_lands(&mut engine, &mut driver, ISLAND, 2);
    let wings = object_in(&engine, Some(A), ZoneKind::Hand, WINGS);
    driver.cast_target(&mut engine, A, wings, Target::Object(theirs));
    driver.resolve(&mut engine);
    assert_creature(&engine, theirs, (4, 4), "Zombie", true);
    assert_creature(&engine, theirs, (4, 4), "Dog", true);
    cast_curse(&mut engine, &mut driver);
    assert_creature(&engine, theirs, (3, 3), "Zombie", false);
    assert_creature(&engine, theirs, (3, 3), "Dog", false);
    driver.checkpoint(&engine);
}

/// The animation continues after its source leaves (rule 611.3a).
#[test]
fn a_global_artifact_animation_continues_after_its_source_leaves() {
    const SONG: &str = "00000000-0000-4000-8000-000000008621";
    const RING: &str = "00000000-0000-4000-8000-000000008622";
    const BREAK: &str = "00000000-0000-4000-8000-000000008623";
    let song = serde_json::json!({"oracle_id":SONG,"name":"Titania's Song","layout":"normal","mana_cost":"{3}{G}","type_line":"Enchantment","oracle_text":"Each noncreature artifact loses all abilities and becomes an artifact creature with power and toughness each equal to its mana value. If this enchantment leaves the battlefield, this effect continues until end of turn."});
    let ring = serde_json::json!({"oracle_id":RING,"name":"Sol Ring","layout":"normal","mana_cost":"{1}","type_line":"Artifact","oracle_text":"{T}: Add {C}{C}.","produced_mana":["C"]});
    let end = serde_json::json!({"oracle_id":BREAK,"name":"Break Probe","layout":"normal","mana_cost":"{0}","type_line":"Instant","oracle_text":"Destroy target enchantment."});
    let pack = super::test_support::oracle_fixture_pack(&format!("{song}\n{ring}\n{end}"));
    let card = |name, zone| PuzzleCard {
        definition: pack.id_for_name(name).unwrap(),
        owner: A,
        zone,
        tapped: false,
        plus_one_counters: 0,
        attached_to: None,
    };
    let cards = vec![
        card("Titania's Song", ZoneKind::Battlefield),
        card("Sol Ring", ZoneKind::Battlefield),
        card("Break Probe", ZoneKind::Hand),
    ];
    let mut engine = MagicEngine::new_puzzle(
        MatchId([60; 16]),
        [60; 32],
        pack,
        &PuzzleSetup {
            life: [20, 20],
            cards,
        },
    )
    .unwrap();
    let mut driver = Driver::new();
    driver.enter_main(&mut engine);
    let song = object_in(&engine, None, ZoneKind::Battlefield, SONG);
    let ring = object_in(&engine, None, ZoneKind::Battlefield, RING);
    let probe = object_in(&engine, Some(A), ZoneKind::Hand, BREAK);
    driver.cast_target(&mut engine, A, probe, Target::Object(song));
    driver.pass_window(&mut engine);
    let c = engine.current_characteristics(ring).unwrap();
    assert_eq!((c.power.unwrap().get(), c.toughness.unwrap().get()), (1, 1));
}

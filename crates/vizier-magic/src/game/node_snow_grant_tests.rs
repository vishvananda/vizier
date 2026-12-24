//! A typed snow grant changes mana provenance only for its duration.
use super::test_support::{Driver, assert_recipient_roots, node_fixture_pack, object_in};
use crate::state::ZoneKind;
use crate::{MagicCommand, MagicEngine, PuzzleCard, PuzzleSetup, Target};
use vizier_core::{MatchId, PlayerId};

const A: PlayerId = PlayerId(1);
const B: PlayerId = PlayerId(2);
const SPELL: &str = "00000000-0000-4000-8000-00000000cb51";
const LAND: &str = "00000000-0000-4000-8000-00000000cb52";

#[test]
fn snow_grant_preserves_basic_land_abilities_and_expires() {
    let source = format!(
        concat!(
            r#"{{"oracle_id":"{}","name":"Snow Grant Witness","layout":"normal","mana_cost":"{{0}}","type_line":"Instant","oracle_text":"Target permanent becomes snow until end of turn."}}"#,
            "\n",
            r#"{{"oracle_id":"{}","name":"Forest","layout":"normal","type_line":"Basic Land — Forest","oracle_text":""}}"#
        ),
        SPELL, LAND
    );
    let pack = node_fixture_pack(&source);
    let place = |id, owner, zone| PuzzleCard {
        definition: pack.id_for_oracle(id).unwrap(),
        owner,
        zone,
        tapped: false,
        plus_one_counters: 0,
        attached_to: None,
    };
    let cards = vec![
        place(SPELL, A, ZoneKind::Hand),
        place(LAND, A, ZoneKind::Battlefield),
        place(LAND, A, ZoneKind::Library),
        place(LAND, B, ZoneKind::Library),
    ];
    let mut engine = MagicEngine::new_puzzle(
        MatchId([123; 16]),
        [123; 32],
        pack,
        &PuzzleSetup {
            life: [20, 20],
            cards,
        },
    )
    .unwrap();
    let mut driver = Driver::new();
    driver.enter_main(&mut engine);
    let land = object_in(&engine, None, ZoneKind::Battlefield, LAND);
    let snow = engine
        .card_pack()
        .catalog()
        .registries
        .supertypes
        .id_for("Snow")
        .unwrap();
    let before = engine.current_characteristics(land).unwrap();
    assert!(!before.type_line.supertypes.contains(&snow));
    let spell = object_in(&engine, Some(A), ZoneKind::Hand, SPELL);
    driver.cast_target(&mut engine, A, spell, Target::Object(land));
    driver.checkpoint(&engine);
    assert_recipient_roots(&engine);
    driver.resolve(&mut engine);
    let changed = engine.current_characteristics(land).unwrap();
    assert!(changed.type_line.supertypes.contains(&snow));
    assert_eq!(changed.type_line.card_types, before.type_line.card_types);
    assert_eq!(changed.type_line.subtypes, before.type_line.subtypes);
    assert_eq!(changed.abilities, before.abilities);
    assert_eq!(changed.colors, before.colors);
    driver.checkpoint(&engine);
    assert_recipient_roots(&engine);
    let activation = engine.available_mana_abilities(A)[0];
    driver.commit(
        &mut engine,
        A,
        MagicCommand::ActivateManaAbility { activation },
    );
    assert!(
        engine.player(A).unwrap().mana[0].snow,
        "mana remembers its source was snow"
    );
    driver.checkpoint(&engine);
    assert_recipient_roots(&engine);
    driver.finish_turn(&mut engine);
    let after = engine.current_characteristics(land).unwrap();
    assert_eq!(after.type_line, before.type_line);
    assert_eq!(after.abilities, before.abilities);
    driver.checkpoint(&engine);
    assert_recipient_roots(&engine);
}

#[test]
fn snow_removal_preserves_land_and_handles_absent_registry() {
    for snow_land in [false, true] {
        let land_type = if snow_land {
            "Basic Snow Land — Forest"
        } else {
            "Basic Land — Forest"
        };
        let source = format!(
            concat!(
                r#"{{"oracle_id":"{}","name":"Snow Removal Witness","layout":"normal","mana_cost":"{{0}}","type_line":"Instant","oracle_text":"Target permanent isn't snow until end of turn."}}"#,
                "\n",
                r#"{{"oracle_id":"{}","name":"Forest","layout":"normal","type_line":"{}","oracle_text":""}}"#
            ),
            SPELL, LAND, land_type
        );
        let pack = node_fixture_pack(&source);
        let registered_snow = pack.catalog().registries.supertypes.id_for("Snow");
        assert_eq!(registered_snow.is_some(), snow_land);
        let place = |id, owner, zone| PuzzleCard {
            definition: pack.id_for_oracle(id).unwrap(),
            owner,
            zone,
            tapped: false,
            plus_one_counters: 0,
            attached_to: None,
        };
        let cards = vec![
            place(SPELL, A, ZoneKind::Hand),
            place(LAND, A, ZoneKind::Battlefield),
            place(LAND, A, ZoneKind::Library),
            place(LAND, B, ZoneKind::Library),
        ];
        let mut engine = MagicEngine::new_puzzle(
            MatchId([124; 16]),
            [124; 32],
            pack,
            &PuzzleSetup {
                life: [20, 20],
                cards,
            },
        )
        .unwrap();
        let mut driver = Driver::new();
        driver.enter_main(&mut engine);
        let land = object_in(&engine, None, ZoneKind::Battlefield, LAND);
        let before = engine.current_characteristics(land).unwrap();
        let spell = object_in(&engine, Some(A), ZoneKind::Hand, SPELL);
        driver.cast_target(&mut engine, A, spell, Target::Object(land));
        driver.resolve(&mut engine);
        let changed = engine.current_characteristics(land).unwrap();
        if let Some(snow) = registered_snow {
            assert!(!changed.type_line.supertypes.contains(&snow));
        }
        assert_eq!(changed.type_line.card_types, before.type_line.card_types);
        assert_eq!(changed.type_line.subtypes, before.type_line.subtypes);
        assert_eq!(changed.abilities, before.abilities);
        driver.checkpoint(&engine);
        assert_recipient_roots(&engine);
        let activation = engine.available_mana_abilities(A)[0];
        driver.commit(
            &mut engine,
            A,
            MagicCommand::ActivateManaAbility { activation },
        );
        assert!(!engine.player(A).unwrap().mana[0].snow);
        driver.finish_turn(&mut engine);
        assert_eq!(
            engine.current_characteristics(land).unwrap().type_line,
            before.type_line
        );
        driver.checkpoint(&engine);
        assert_recipient_roots(&engine);
    }
}

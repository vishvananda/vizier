//! A literal replacement uses the color layer and expires at the stated boundary.
use super::test_support::{
    Driver, assert_recipient_roots, move_to_zone, node_fixture_pack, object_in,
};
use crate::state::{ObjectRole, ZoneKind};
use crate::{MagicEngine, PuzzleCard, PuzzleSetup, Target};
use vizier_content_magic::ManaColor;
use vizier_core::{MatchId, PlayerId};

const A: PlayerId = PlayerId(1);
const B: PlayerId = PlayerId(2);
const BLUE: &str = "00000000-0000-4000-8000-00000000cb31";
const RED: &str = "00000000-0000-4000-8000-00000000cb32";
const TARGET: &str = "00000000-0000-4000-8000-00000000cb33";
const LAND: &str = "00000000-0000-4000-8000-00000000cb34";

#[test]
fn literal_color_replacement_obeys_timestamp_expiration_and_incarnation() {
    let source = format!(
        concat!(
            r#"{{"oracle_id":"{}","name":"Blue Color Witness","layout":"normal","mana_cost":"{{0}}","type_line":"Instant","oracle_text":"Target creature becomes blue until end of turn."}}"#,
            "\n",
            r#"{{"oracle_id":"{}","name":"Red Color Witness","layout":"normal","mana_cost":"{{0}}","type_line":"Instant","oracle_text":"Target creature becomes red until end of turn."}}"#,
            "\n",
            r#"{{"oracle_id":"{}","name":"Two Color Witness","layout":"normal","mana_cost":"{{R}}{{G}}","type_line":"Creature — Elf","power":"2","toughness":"2","oracle_text":""}}"#,
            "\n",
            r#"{{"oracle_id":"{}","name":"Forest","layout":"normal","type_line":"Basic Land — Forest","oracle_text":""}}"#
        ),
        BLUE, RED, TARGET, LAND
    );
    let pack = node_fixture_pack(&source);
    let original_colors = ManaColor::Red.runtime_bit() | ManaColor::Green.runtime_bit();
    for departed in [false, true] {
        let place = |id, owner, zone| PuzzleCard {
            definition: pack.id_for_oracle(id).unwrap(),
            owner,
            zone,
            tapped: false,
            plus_one_counters: 0,
            attached_to: None,
        };
        let cards = vec![
            place(BLUE, A, ZoneKind::Hand),
            place(RED, A, ZoneKind::Hand),
            place(TARGET, B, ZoneKind::Battlefield),
            place(LAND, A, ZoneKind::Library),
            place(LAND, B, ZoneKind::Library),
        ];
        let mut engine = MagicEngine::new_puzzle(
            MatchId([121; 16]),
            [121; 32],
            pack.clone(),
            &PuzzleSetup {
                life: [20, 20],
                cards,
            },
        )
        .unwrap();
        let mut driver = Driver::new();
        driver.enter_main(&mut engine);
        let original = object_in(&engine, None, ZoneKind::Battlefield, TARGET);
        assert_eq!(
            engine
                .current_characteristics(original)
                .unwrap()
                .colors
                .bits(),
            original_colors
        );
        let role = engine.state.active_object(original).unwrap().role.clone();
        let blue = object_in(&engine, Some(A), ZoneKind::Hand, BLUE);
        driver.cast_target(&mut engine, A, blue, Target::Object(original));
        if departed {
            move_to_zone(
                &mut engine,
                original,
                ZoneKind::Graveyard,
                Some(B),
                ObjectRole::ZoneCard,
                driver.next_command,
            );
            driver.next_command += 1;
            let grave = object_in(&engine, Some(B), ZoneKind::Graveyard, TARGET);
            move_to_zone(
                &mut engine,
                grave,
                ZoneKind::Battlefield,
                None,
                role,
                driver.next_command,
            );
            driver.next_command += 1;
        }
        driver.checkpoint(&engine);
        assert_recipient_roots(&engine);
        driver.resolve(&mut engine);
        let current = object_in(&engine, None, ZoneKind::Battlefield, TARGET);
        if departed {
            assert_ne!(current, original);
            assert_eq!(
                engine
                    .current_characteristics(current)
                    .unwrap()
                    .colors
                    .bits(),
                original_colors
            );
        } else {
            assert_eq!(
                engine
                    .current_characteristics(current)
                    .unwrap()
                    .colors
                    .bits(),
                ManaColor::Blue.runtime_bit()
            );
            driver.checkpoint(&engine);
            assert_recipient_roots(&engine);
            let red = object_in(&engine, Some(A), ZoneKind::Hand, RED);
            driver.cast_target(&mut engine, A, red, Target::Object(current));
            driver.resolve(&mut engine);
            assert_eq!(
                engine
                    .current_characteristics(current)
                    .unwrap()
                    .colors
                    .bits(),
                ManaColor::Red.runtime_bit()
            );
            driver.checkpoint(&engine);
            assert_recipient_roots(&engine);
            driver.finish_turn(&mut engine);
            assert_eq!(
                engine
                    .current_characteristics(current)
                    .unwrap()
                    .colors
                    .bits(),
                original_colors
            );
        }
        driver.checkpoint(&engine);
        assert_recipient_roots(&engine);
    }
}

fn mixed_source() -> String {
    format!(
        concat!(
            r#"{{"oracle_id":"{}","name":"Mixed Color Witness","layout":"normal","mana_cost":"{{0}}","type_line":"Instant","oracle_text":"Target spell or permanent becomes blue until end of turn."}}"#,
            "\n",
            r#"{{"oracle_id":"{}","name":"Colorless Creature Witness","layout":"normal","mana_cost":"{{0}}","type_line":"Artifact Creature — Construct","power":"2","toughness":"2","oracle_text":""}}"#,
            "\n",
            r#"{{"oracle_id":"{}","name":"Forest","layout":"normal","type_line":"Basic Land — Forest","oracle_text":""}}"#
        ),
        BLUE, TARGET, LAND
    )
}

/// The same target contract accepts either zone and keeps the color only on
/// the spell's rules-defined permanent successor, never a later incarnation.
#[test]
fn mixed_target_color_follows_spell_successor_and_expires() {
    let source = mixed_source();
    let pack = node_fixture_pack(&source);
    for spell_target in [false, true] {
        let place = |id, owner, zone| PuzzleCard {
            definition: pack.id_for_oracle(id).unwrap(),
            owner,
            zone,
            tapped: false,
            plus_one_counters: 0,
            attached_to: None,
        };
        let cards = vec![
            place(BLUE, A, ZoneKind::Hand),
            place(
                TARGET,
                A,
                if spell_target {
                    ZoneKind::Hand
                } else {
                    ZoneKind::Battlefield
                },
            ),
            place(LAND, A, ZoneKind::Library),
            place(LAND, B, ZoneKind::Library),
        ];
        let mut engine = MagicEngine::new_puzzle(
            MatchId([123; 16]),
            [123; 32],
            pack.clone(),
            &PuzzleSetup {
                life: [20, 20],
                cards,
            },
        )
        .unwrap();
        let mut driver = Driver::new();
        driver.enter_main(&mut engine);
        if spell_target {
            let creature = object_in(&engine, Some(A), ZoneKind::Hand, TARGET);
            driver.commit(
                &mut engine,
                A,
                crate::MagicCommand::CastSpell { object: creature },
            );
        }
        let target = object_in(
            &engine,
            None,
            if spell_target {
                ZoneKind::Stack
            } else {
                ZoneKind::Battlefield
            },
            TARGET,
        );
        let blue = object_in(&engine, Some(A), ZoneKind::Hand, BLUE);
        let outcome = driver.submit(
            &mut engine,
            A,
            crate::MagicCommand::CastSpell { object: blue },
            String::new(),
        );
        let crate::MagicOutcome::Suspended(decision) = outcome else {
            panic!("expected target choice");
        };
        assert_recipient_roots(&engine);
        assert!(decision.choose_single(Target::Player(B)).is_none());
        driver.commit(
            &mut engine,
            A,
            decision.choose_single(Target::Object(target)).unwrap(),
        );
        driver.checkpoint(&engine);
        assert_recipient_roots(&engine);
        driver.resolve(&mut engine);
        assert_eq!(
            engine
                .current_characteristics(target)
                .unwrap()
                .colors
                .bits(),
            ManaColor::Blue.runtime_bit()
        );
        driver.checkpoint(&engine);
        assert_recipient_roots(&engine);
        if spell_target {
            driver.resolve(&mut engine);
        }
        let permanent = object_in(&engine, None, ZoneKind::Battlefield, TARGET);
        assert_eq!(
            engine
                .current_characteristics(permanent)
                .unwrap()
                .colors
                .bits(),
            ManaColor::Blue.runtime_bit()
        );
        driver.checkpoint(&engine);
        assert_recipient_roots(&engine);
        driver.finish_turn(&mut engine);
        assert_eq!(
            engine
                .current_characteristics(permanent)
                .unwrap()
                .colors
                .bits(),
            0
        );
        driver.checkpoint(&engine);
        assert_recipient_roots(&engine);
    }
}

fn ability_source() -> String {
    format!(
        concat!(
            r#"{{"oracle_id":"{}","name":"Color Ability Witness","layout":"normal","mana_cost":"{{0}}","type_line":"Artifact","oracle_text":"{{0}}: Target spell or permanent becomes blue until end of turn."}}"#,
            "\n",
            r#"{{"oracle_id":"{}","name":"Destroy Witness","layout":"normal","mana_cost":"{{0}}","type_line":"Instant","oracle_text":"Destroy target artifact."}}"#,
            "\n",
            r#"{{"oracle_id":"{}","name":"Target Witness","layout":"normal","mana_cost":"{{0}}","type_line":"Creature — Elf","power":"2","toughness":"2","oracle_text":""}}"#,
            "\n",
            r#"{{"oracle_id":"{}","name":"Forest","layout":"normal","type_line":"Basic Land — Forest","oracle_text":""}}"#
        ),
        BLUE, RED, TARGET, LAND
    )
}

#[test]
fn mixed_target_color_ability_survives_departure_of_its_source() {
    let source = ability_source();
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
        place(BLUE, A, ZoneKind::Battlefield),
        place(RED, A, ZoneKind::Hand),
        place(TARGET, B, ZoneKind::Battlefield),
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
    let source = object_in(&engine, None, ZoneKind::Battlefield, BLUE);
    let target = object_in(&engine, None, ZoneKind::Battlefield, TARGET);
    let outcome = driver.submit(
        &mut engine,
        A,
        crate::MagicCommand::ActivateAbility {
            activation: crate::AbilityActivation {
                source,
                ability_ordinal: 0,
            },
        },
        String::new(),
    );
    let crate::MagicOutcome::Suspended(decision) = outcome else {
        panic!("target choice")
    };
    driver.commit(
        &mut engine,
        A,
        decision.choose_single(Target::Object(target)).unwrap(),
    );
    let destroy = object_in(&engine, Some(A), ZoneKind::Hand, RED);
    driver.cast_target(&mut engine, A, destroy, Target::Object(source));
    driver.resolve(&mut engine);
    assert!(engine.state.active_object(source).is_none());
    assert_recipient_roots(&engine);
    driver.resolve(&mut engine);
    assert_eq!(
        engine
            .current_characteristics(target)
            .unwrap()
            .colors
            .bits(),
        ManaColor::Blue.runtime_bit()
    );
    assert_recipient_roots(&engine);
}

#[path = "node_literal_color_wire_tests.rs"]
mod wire_tests;

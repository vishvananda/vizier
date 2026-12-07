//! Exercise actual counter resolution, layer composition and incarnation reset.
use super::test_support::{Driver, change_power, move_to_zone, setup_battlefield};
use crate::state::{ObjectRole, ZoneKind};
use crate::{AbilityActivation, MagicCommand};
use vizier_core::{MatchId, PlayerId};
const ORACLE: &str = "00000000-0000-4000-8000-000000000711";
const CARDS: &str = include_str!("../../../../fixtures/cards/leveler-foundation.jsonl");

fn activate(driver: &mut Driver, engine: &mut crate::MagicEngine, source: vizier_core::ObjectId) {
    driver.commit(
        engine,
        PlayerId(1),
        MagicCommand::ActivateAbility {
            activation: AbilityActivation {
                source,
                ability_ordinal: 0,
            },
        },
    );
}

pub(crate) fn counters_gate_bands_and_checkpoints_preserve_resolution() {
    let (mut engine, _, mut driver, first, _) =
        setup_battlefield(MatchId([71; 16]), CARDS, &[ORACLE], &[]);
    let source = first[0];
    let trample = engine
        .card_pack()
        .catalog()
        .registries
        .keywords
        .id_for("Trample")
        .unwrap();
    driver.enter_main(&mut engine);
    for count in 0..=5 {
        let current = engine.current_characteristics(source).unwrap();
        let expected = match count {
            0 => 2,
            1..=3 => 4,
            _ => 6,
        };
        assert_eq!(current.power.unwrap().get(), expected);
        assert_eq!(current.toughness.unwrap().get(), expected);
        assert_eq!(current.keywords.contains(&trample), count >= 4);
        if count < 5 {
            activate(&mut driver, &mut engine, source);
            driver.checkpoint(&engine);
            driver.resolve(&mut engine);
        }
    }
    change_power(&mut engine, source, 2);
    assert_eq!(
        engine
            .current_characteristics(source)
            .unwrap()
            .power
            .unwrap()
            .get(),
        8
    );
}

pub(crate) fn a_new_incarnation_loses_bands_and_stale_activation_cannot_level_it() {
    let (mut engine, _, mut driver, first, _) =
        setup_battlefield(MatchId([72; 16]), CARDS, &[ORACLE], &[]);
    let source = first[0];
    driver.enter_main(&mut engine);
    activate(&mut driver, &mut engine, source);
    driver.resolve(&mut engine);
    assert_eq!(
        engine
            .current_characteristics(source)
            .unwrap()
            .power
            .unwrap()
            .get(),
        4
    );
    activate(&mut driver, &mut engine, source);
    move_to_zone(
        &mut engine,
        source,
        ZoneKind::Hand,
        Some(PlayerId(1)),
        ObjectRole::ZoneCard,
        driver.next_command,
    );
    driver.next_command += 1;
    let returned = engine.objects_in(engine.location(ZoneKind::Hand, Some(PlayerId(1))))[0];
    assert_eq!(
        engine
            .current_characteristics(returned)
            .unwrap()
            .power
            .unwrap()
            .get(),
        2
    );
    driver.resolve(&mut engine);
    assert!(
        engine
            .state
            .active_object(returned)
            .unwrap()
            .counters
            .is_empty()
    );
    driver.commit(
        &mut engine,
        PlayerId(1),
        MagicCommand::CastSpell { object: returned },
    );
    driver.resolve(&mut engine);
    let returned = super::test_support::object_in(&engine, None, ZoneKind::Battlefield, ORACLE);
    assert_eq!(
        engine
            .current_characteristics(returned)
            .unwrap()
            .power
            .unwrap()
            .get(),
        2
    );
    activate(&mut driver, &mut engine, returned);
    driver.resolve(&mut engine);
    assert_eq!(
        engine
            .current_characteristics(returned)
            .unwrap()
            .power
            .unwrap()
            .get(),
        4
    );
}

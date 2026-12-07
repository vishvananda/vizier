use super::test_support::{CARDS, FOREST, move_to_zone, setup_battlefield};
use super::*;
use crate::state::{ObjectRole, ZoneKind};
use vizier_core::{MatchId, PlayerId};

const SUBJECT: &str = "00000000-0000-4000-8000-000000007712";
const SOURCE: &str = r#"{"oracle_id":"00000000-0000-4000-8000-000000007712","name":"Generic Land Allowance","layout":"normal","type_line":"Enchantment","oracle_text":"You may play an additional land on each of your turns."}"#;

pub(super) fn allowance_stacks_and_tracks_current_control_phasing_and_departure() {
    let (mut engine, _, mut driver, first, _) = setup_battlefield(
        MatchId([71; 16]),
        &format!("{CARDS}\n{SOURCE}"),
        &[SUBJECT, SUBJECT, FOREST, FOREST, FOREST, FOREST],
        &[],
    );
    let player = PlayerId(1);
    for (index, object) in first[2..].iter().copied().enumerate() {
        move_to_zone(
            &mut engine,
            object,
            ZoneKind::Hand,
            Some(player),
            ObjectRole::ZoneCard,
            100 + index as u64,
        );
    }
    let mut lands = engine
        .objects_in(engine.location(ZoneKind::Hand, Some(player)))
        .to_vec();
    for _ in 0..2 {
        driver.commit(
            &mut engine,
            player,
            MagicCommand::PlayLand {
                object: lands.pop().unwrap(),
            },
        );
    }
    assert!(engine.land_play_allowed(player));
    assert!(!engine.land_play_allowed(PlayerId(2)));
    let ObjectRole::Permanent(permanent) =
        &mut engine.state.objects_mut().get_mut(first[0]).unwrap().role
    else {
        panic!("permanent")
    };
    permanent.phased_out = true;
    assert!(!engine.land_play_allowed(player));
    let ObjectRole::Permanent(permanent) =
        &mut engine.state.objects_mut().get_mut(first[0]).unwrap().role
    else {
        panic!("permanent")
    };
    permanent.phased_out = false;
    permanent.base_controller = PlayerId(2);
    assert!(!engine.land_play_allowed(player));
    let ObjectRole::Permanent(permanent) =
        &mut engine.state.objects_mut().get_mut(first[0]).unwrap().role
    else {
        panic!("permanent")
    };
    permanent.base_controller = player;
    assert!(engine.land_play_allowed(player));
    let record = engine.serialization_record();
    let restored = MagicEngine::from_serialization_record(engine.pack.clone(), record).unwrap();
    assert!(restored.land_play_allowed(player));
    driver.commit(
        &mut engine,
        player,
        MagicCommand::PlayLand {
            object: lands.pop().unwrap(),
        },
    );
    driver.rejected(
        &mut engine,
        player,
        MagicCommand::PlayLand {
            object: *lands.last().unwrap(),
        },
        CommandRejection::LandLimit,
    );
    move_to_zone(
        &mut engine,
        first[0],
        ZoneKind::Graveyard,
        Some(player),
        ObjectRole::ZoneCard,
        200,
    );
    assert!(
        !engine.land_play_allowed(player),
        "departure cannot reset the used allowance"
    );
    driver.finish_turn(&mut engine);
    driver.finish_turn(&mut engine);
    driver.enter_main(&mut engine);
    assert!(engine.land_play_allowed(player), "a new turn resets usage");
    driver.commit(
        &mut engine,
        player,
        MagicCommand::PlayLand {
            object: lands.pop().unwrap(),
        },
    );
    assert!(engine.land_play_allowed(player));
}

#[test]
fn reentered_land_permission_keeps_the_turns_used_land_count() {
    super::graveyard_land_play_tests::permission_follows_control_phasing_departure_and_land_usage();
    super::graveyard_land_play_tests::issued_graveyard_land_play_roundtrips_both_recipients_and_independent_roots();
    let (mut engine, _, mut driver, first, _) = setup_battlefield(
        MatchId([72; 16]),
        &format!("{CARDS}\n{SOURCE}"),
        &[SUBJECT, FOREST, FOREST],
        &[],
    );
    let player = PlayerId(1);
    let original = first[0];
    let role = engine.state.objects().get(original).unwrap().role.clone();
    for (index, object) in first[1..].iter().copied().enumerate() {
        move_to_zone(
            &mut engine,
            object,
            ZoneKind::Hand,
            Some(player),
            ObjectRole::ZoneCard,
            100 + index as u64,
        );
    }
    let lands = engine
        .objects_in(engine.location(ZoneKind::Hand, Some(player)))
        .to_vec();
    for object in lands {
        driver.commit(&mut engine, player, MagicCommand::PlayLand { object });
    }
    assert!(!engine.land_play_allowed(player));
    move_to_zone(
        &mut engine,
        original,
        ZoneKind::Graveyard,
        Some(player),
        ObjectRole::ZoneCard,
        200,
    );
    let departed = engine.objects_in(engine.location(ZoneKind::Graveyard, Some(player)))[0];
    assert_ne!(original, departed);
    assert!(!engine.land_play_allowed(player));
    move_to_zone(
        &mut engine,
        departed,
        ZoneKind::Battlefield,
        None,
        role,
        201,
    );
    assert!(
        !engine.land_play_allowed(player),
        "a new source incarnation must not reset the player's used land count"
    );
    driver.finish_turn(&mut engine);
    driver.finish_turn(&mut engine);
    driver.enter_main(&mut engine);
    assert!(engine.land_play_allowed(player));
}

#[test]
fn station_land_allowance_tracks_threshold_in_both_directions() {
    let source = SOURCE
        .replace(
            "You may play an additional land on each of your turns.",
            "Station\\n3+ | You may play an additional land on each of your turns.",
        )
        .replace("Enchantment", "Artifact — Spacecraft");
    let (mut engine, _, mut driver, first, _) = setup_battlefield(
        MatchId([73; 16]),
        &format!("{CARDS}\n{source}"),
        &[SUBJECT, FOREST],
        &[],
    );
    let player = PlayerId(1);
    move_to_zone(
        &mut engine,
        first[1],
        ZoneKind::Hand,
        Some(player),
        ObjectRole::ZoneCard,
        100,
    );
    let object = engine.objects_in(engine.location(ZoneKind::Hand, Some(player)))[0];
    driver.commit(&mut engine, player, MagicCommand::PlayLand { object });
    for count in [0, 2, 3, 4, 2, 3, 0] {
        engine
            .state
            .objects_mut()
            .get_mut(first[0])
            .unwrap()
            .counters
            .insert(super::CHARGE_COUNTER, vizier_core::CheckedI64::new(count));
        assert_eq!(
            engine.land_play_allowed(player),
            count >= 3,
            "{count} counters"
        );
    }
}

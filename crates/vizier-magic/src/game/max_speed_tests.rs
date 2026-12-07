use super::{
    MagicEngine, MagicOutcome,
    test_support::{self, Driver},
};
use crate::state::{MagicEventKind, PlayerSpeed, RulesSource};
use vizier_core::{MatchId, PlayerId};

const A: PlayerId = PlayerId(1);
const B: PlayerId = PlayerId(2);
const SUBJECT: &str = "00000000-0000-4000-8000-000000012178";

fn board(body: &str) -> (MagicEngine, Driver, vizier_core::ObjectId) {
    let generic = serde_json::json!({
        "oracle_id": SUBJECT, "name": "Generic Max Speed Subject", "layout": "normal",
        "mana_cost": "{1}", "type_line": "Artifact Creature", "power": "2", "toughness": "3",
        "oracle_text": format!("Start your engines!\nMax speed — {body}")
    });
    let cards = format!("{}\n{generic}", test_support::CARDS);
    let (mut engine, _, mut driver, objects, _) =
        test_support::setup_battlefield(MatchId([178; 16]), &cards, &[SUBJECT], &[]);
    driver.enter_main(&mut engine);
    (engine, driver, objects[0])
}

fn speed(engine: &mut MagicEngine, driver: &mut Driver, player: PlayerId, value: u8) {
    let event = MagicEventKind::SpeedChanged {
        game: engine.state.root_game,
        player,
        before: engine.player(player).unwrap().speed,
        after: PlayerSpeed {
            value,
            triggered_turn: None,
        },
    };
    let result = engine.commit_with_state_based(
        driver.meta(engine, A),
        RulesSource::Rule(super::speed::RULE),
        vec![event],
        A,
    );
    assert!(matches!(result, MagicOutcome::Committed(_)), "{result:?}");
    driver.next_command += 1;
}

pub(super) fn max_speed_static_bonus_uses_controller_and_tracks_speed_changes() {
    let (mut engine, mut driver, subject) = board("This creature gets +1/+2.");
    for value in [0, 1, 2, 3, 4, 2, 4] {
        speed(&mut engine, &mut driver, A, value);
        let current = engine.current_characteristics(subject).unwrap();
        assert_eq!(current.power.unwrap().get(), if value == 4 { 3 } else { 2 });
        assert_eq!(
            current.toughness.unwrap().get(),
            if value == 4 { 5 } else { 3 }
        );
    }
    speed(&mut engine, &mut driver, A, 3);
    speed(&mut engine, &mut driver, B, 4);
    assert_eq!(
        engine
            .current_characteristics(subject)
            .unwrap()
            .power
            .unwrap()
            .get(),
        2
    );
}

pub(super) fn max_speed_grants_and_removes_an_activated_ability() {
    super::max_speed_graveyard_tests::max_speed_graveyard_activation_appears_only_at_max_speed();
    let (mut engine, mut driver, subject) = board("{1}: Draw a card.");
    for value in [1, 3, 4, 2] {
        speed(&mut engine, &mut driver, A, value);
        assert_eq!(
            engine.effective_activated_abilities(subject).unwrap().len(),
            usize::from(value == 4)
        );
    }
}

pub(super) fn max_speed_mana_ability_keeps_its_printed_ordinal() {
    let (mut engine, mut driver, subject) = board("{T}: Add {R}{R}.");
    assert!(
        engine
            .effective_mana_ability_definition(subject, 1)
            .is_none()
    );
    speed(&mut engine, &mut driver, A, 4);
    let ability = engine
        .effective_mana_ability_definition(subject, 1)
        .unwrap();
    assert!(ability.activation.as_ref().unwrap().is_mana_ability);
    assert!(
        engine
            .effective_mana_ability_definition(subject, 0)
            .is_none()
    );
    speed(&mut engine, &mut driver, A, 3);
    assert!(
        engine
            .effective_mana_ability_definition(subject, 1)
            .is_none()
    );
}

#[test]
fn max_speed_grant_reenters_on_a_new_incarnation() {
    use crate::state::{ObjectRole, ZoneKind};
    max_speed_graveyard_grant_uses_owner_zone_and_current_incarnation();
    graveyard_grant_tracks_zone_and_owner_speed();
    let (mut engine, mut driver, subject) = board("{T}: Add {R}{R}.");
    let permanent = engine.state.objects().get(subject).unwrap().role.clone();
    speed(&mut engine, &mut driver, A, 4);
    assert!(
        engine
            .effective_mana_ability_definition(subject, 1)
            .is_some()
    );
    test_support::move_to_zone(
        &mut engine,
        subject,
        ZoneKind::Hand,
        Some(A),
        ObjectRole::ZoneCard,
        driver.next_command,
    );
    driver.next_command += 1;
    assert!(
        engine
            .effective_mana_ability_definition(subject, 1)
            .is_none()
    );
    let in_hand = test_support::object_in(&engine, Some(A), ZoneKind::Hand, SUBJECT);
    speed(&mut engine, &mut driver, A, 3);
    test_support::move_to_zone(
        &mut engine,
        in_hand,
        ZoneKind::Battlefield,
        None,
        permanent,
        driver.next_command,
    );
    driver.next_command += 1;
    let returned = test_support::object_in(&engine, None, ZoneKind::Battlefield, SUBJECT);
    assert_ne!(returned, subject);
    assert!(
        engine
            .effective_mana_ability_definition(returned, 1)
            .is_none()
    );
    speed(&mut engine, &mut driver, A, 4);
    assert!(
        engine
            .effective_mana_ability_definition(returned, 1)
            .is_some()
    );
    assert!(
        engine
            .effective_mana_ability_definition(subject, 1)
            .is_none()
    );
}

fn max_speed_graveyard_grant_uses_owner_zone_and_current_incarnation() {
    use crate::state::{ObjectRole, ZoneKind};
    let (mut engine, mut driver, battlefield) =
        board("{0}, Exile this card from your graveyard: Draw a card.");
    speed(&mut engine, &mut driver, A, 4);
    assert!(
        engine
            .effective_activated_abilities(battlefield)
            .unwrap()
            .is_empty()
    );
    test_support::move_to_zone(
        &mut engine,
        battlefield,
        ZoneKind::Graveyard,
        Some(A),
        ObjectRole::ZoneCard,
        driver.next_command,
    );
    driver.next_command += 1;
    let graveyard = test_support::object_in(&engine, Some(A), ZoneKind::Graveyard, SUBJECT);
    for value in [1, 3, 4, 2, 4] {
        speed(&mut engine, &mut driver, A, value);
        let abilities = engine.effective_activated_abilities(graveyard).unwrap();
        assert_eq!(abilities.len(), usize::from(value == 4));
        if value == 4 {
            assert_eq!(abilities[0].0, 1);
        }
    }
    speed(&mut engine, &mut driver, A, 3);
    speed(&mut engine, &mut driver, B, 4);
    assert!(
        engine
            .effective_activated_abilities(graveyard)
            .unwrap()
            .is_empty()
    );
    speed(&mut engine, &mut driver, A, 4);
    test_support::move_to_zone(
        &mut engine,
        graveyard,
        ZoneKind::Hand,
        Some(A),
        ObjectRole::ZoneCard,
        driver.next_command,
    );
    driver.next_command += 1;
    let hand = test_support::object_in(&engine, Some(A), ZoneKind::Hand, SUBJECT);
    assert!(
        engine
            .effective_activated_abilities(hand)
            .unwrap()
            .is_empty()
    );
    assert!(
        engine
            .effective_activated_ability_definition(graveyard, 1)
            .is_none()
    );
    test_support::move_to_zone(
        &mut engine,
        hand,
        ZoneKind::Graveyard,
        Some(A),
        ObjectRole::ZoneCard,
        driver.next_command,
    );
    let returned = test_support::object_in(&engine, Some(A), ZoneKind::Graveyard, SUBJECT);
    assert_ne!(returned, graveyard);
    assert!(
        engine
            .effective_activated_ability_definition(returned, 1)
            .is_some()
    );
    assert!(
        engine
            .effective_activated_ability_definition(graveyard, 1)
            .is_none()
    );
}

fn graveyard_grant_tracks_zone_and_owner_speed() {
    use crate::state::{ObjectRole, ZoneKind};
    let (mut engine, mut driver, mut subject) =
        board("{3}, Exile this card from your graveyard: Draw a card.");
    speed(&mut engine, &mut driver, A, 4);
    assert!(
        engine
            .effective_activated_abilities(subject)
            .unwrap()
            .is_empty()
    );
    for (zone, zone_owner) in [
        (ZoneKind::Hand, Some(A)),
        (ZoneKind::Graveyard, Some(A)),
        (ZoneKind::Exile, None),
        (ZoneKind::Graveyard, Some(A)),
    ] {
        let previous = subject;
        test_support::move_to_zone(
            &mut engine,
            subject,
            zone,
            zone_owner,
            ObjectRole::ZoneCard,
            driver.next_command,
        );
        driver.next_command += 1;
        subject = test_support::object_in(&engine, zone_owner, zone, SUBJECT);
        assert_ne!(subject, previous);
        assert!(engine.effective_activated_abilities(previous).is_none());
        speed(&mut engine, &mut driver, B, 4);
        for value in [0, 1, 3, 4, 2, 4] {
            speed(&mut engine, &mut driver, A, value);
            let abilities = engine.effective_activated_abilities(subject).unwrap();
            let active = zone == ZoneKind::Graveyard && value == 4;
            assert_eq!(
                abilities.len(),
                usize::from(active),
                "zone {zone:?}, speed {value}"
            );
            if active {
                assert_eq!(abilities[0].0, 1);
            }
        }
    }
}

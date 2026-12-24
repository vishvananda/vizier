use super::test_support::{Driver, engine_with_card_source_and_opening, move_to_zone};
use super::{AbilityActivation, MagicCommand};
use crate::state::{ObjectRole, ZoneKind};
use vizier_core::{MatchId, PlayerId};

const SUBJECT: &str = "00000000-0000-4000-8000-00000000b002";
pub(super) const SOURCE: &str = r#"{"oracle_id":"00000000-0000-4000-8000-00000000b002","name":"Generic Unearth Subject","layout":"normal","mana_cost":"{0}","type_line":"Creature — Beast","oracle_text":"Unearth {0}","power":"3","toughness":"3","keywords":["Unearth"]}"#;

#[test]
fn unearth_concurrent_instances_exile_only_the_returned_incarnations() {
    super::eternalize_tests::exile_cost_copy_exceptions_and_checkpoint();
    let mut engine = engine_with_card_source_and_opening(
        MatchId(*b"unearth-proof001"),
        SOURCE,
        &[SUBJECT; 12],
        &[SUBJECT; 12],
        3,
    );
    let hand = engine
        .objects_in(engine.location(ZoneKind::Hand, Some(PlayerId(1))))
        .to_vec();
    for (index, object) in hand[..2].iter().enumerate() {
        move_to_zone(
            &mut engine,
            *object,
            ZoneKind::Graveyard,
            Some(PlayerId(1)),
            ObjectRole::ZoneCard,
            index as u64 + 1,
        );
    }
    let mut driver = Driver {
        next_command: 10,
        restored: Vec::new(),
    };
    driver.enter_main(&mut engine);
    let grave = engine
        .objects_in(engine.location(ZoneKind::Graveyard, Some(PlayerId(1))))
        .to_vec();
    for object in &grave {
        driver.commit(
            &mut engine,
            PlayerId(1),
            MagicCommand::ActivateAbility {
                activation: AbilityActivation {
                    source: *object,
                    ability_ordinal: 0,
                },
            },
        );
        driver.resolve(&mut engine);
    }
    let returned = engine
        .objects_in(engine.location(ZoneKind::Battlefield, None))
        .to_vec();
    assert_eq!(returned.len(), 2);
    let haste = engine
        .pack
        .catalog()
        .registries
        .keywords
        .id_for("Haste")
        .unwrap();
    for object in &returned {
        assert!(
            engine
                .current_characteristics(*object)
                .unwrap()
                .keywords
                .contains(&haste)
        );
    }
    move_to_zone(
        &mut engine,
        returned[0],
        ZoneKind::Hand,
        Some(PlayerId(1)),
        ObjectRole::ZoneCard,
        100,
    );
    let exile = engine
        .objects_in(engine.location(ZoneKind::Exile, None))
        .to_vec();
    assert_eq!(exile.len(), 1);
    assert!(
        !engine
            .objects_in(engine.location(ZoneKind::Hand, Some(PlayerId(1))))
            .contains(&returned[0])
    );
    let role = super::actions::permanent(PlayerId(1), engine.state.next_timestamp, false);
    move_to_zone(
        &mut engine,
        exile[0],
        ZoneKind::Battlefield,
        None,
        role,
        101,
    );
    let reincarnation = engine
        .objects_in(engine.location(ZoneKind::Battlefield, None))
        .iter()
        .copied()
        .find(|object| *object != returned[1])
        .unwrap();
    assert_ne!(reincarnation, returned[0]);
    assert!(
        !engine
            .current_characteristics(reincarnation)
            .unwrap()
            .keywords
            .contains(&haste)
    );
    driver.finish_turn(&mut engine);
    assert_eq!(
        engine.objects_in(engine.location(ZoneKind::Battlefield, None)),
        vec![reincarnation]
    );
    assert_eq!(
        engine
            .objects_in(engine.location(ZoneKind::Exile, None))
            .len(),
        1
    );
    move_to_zone(
        &mut engine,
        reincarnation,
        ZoneKind::Hand,
        Some(PlayerId(1)),
        ObjectRole::ZoneCard,
        102,
    );
    assert!(
        engine
            .objects_in(engine.location(ZoneKind::Battlefield, None))
            .is_empty()
    );
    assert_eq!(
        engine
            .objects_in(engine.location(ZoneKind::Exile, None))
            .len(),
        1
    );
}

#[test]
fn unearth_resolution_does_not_follow_a_departed_graveyard_incarnation() {
    let mut engine = engine_with_card_source_and_opening(
        MatchId(*b"unearth-proof002"),
        SOURCE,
        &[SUBJECT; 12],
        &[SUBJECT; 12],
        2,
    );
    let object = engine.objects_in(engine.location(ZoneKind::Hand, Some(PlayerId(1))))[0];
    move_to_zone(
        &mut engine,
        object,
        ZoneKind::Graveyard,
        Some(PlayerId(1)),
        ObjectRole::ZoneCard,
        1,
    );
    let mut driver = Driver {
        next_command: 10,
        restored: Vec::new(),
    };
    driver.enter_main(&mut engine);
    let object = engine.objects_in(engine.location(ZoneKind::Graveyard, Some(PlayerId(1))))[0];
    driver.commit(
        &mut engine,
        PlayerId(1),
        MagicCommand::ActivateAbility {
            activation: AbilityActivation {
                source: object,
                ability_ordinal: 0,
            },
        },
    );
    move_to_zone(
        &mut engine,
        object,
        ZoneKind::Exile,
        None,
        ObjectRole::ZoneCard,
        100,
    );
    let exile = engine.objects_in(engine.location(ZoneKind::Exile, None))[0];
    move_to_zone(
        &mut engine,
        exile,
        ZoneKind::Graveyard,
        Some(PlayerId(1)),
        ObjectRole::ZoneCard,
        101,
    );
    let returned = engine.objects_in(engine.location(ZoneKind::Graveyard, Some(PlayerId(1))))[0];
    assert_ne!(returned, object);
    driver.resolve(&mut engine);
    assert!(
        engine
            .objects_in(engine.location(ZoneKind::Battlefield, None))
            .is_empty()
    );
    assert_eq!(
        engine.objects_in(engine.location(ZoneKind::Graveyard, Some(PlayerId(1)))),
        vec![returned]
    );
}

//! Runtime undying tests retain checkpoint and command-replay comparisons.
use super::test_support::{BEARS, CARDS, object_in, setup_two_creatures};
use super::{AbilityActivation, MagicCommand};
use crate::state::ZoneKind;
use vizier_core::{MatchId, PlayerId};

pub(in crate::game) fn sacrifice_returns_once_and_preserves_last_known_counter_condition() {
    const SUBJECT: &str = "00000000-0000-4000-8000-00000000dd02";
    let cards = format!(
        "{CARDS}\n{}",
        r#"{"oracle_id":"00000000-0000-4000-8000-00000000dd02","name":"Generic Undying Runtime Subject","layout":"normal","mana_cost":"{0}","type_line":"Creature","power":"2","toughness":"2","oracle_text":"Undying\n{0}, Sacrifice this creature: You gain 1 life."}"#
    );
    let (mut engine, _initial, mut driver, subject, _) =
        setup_two_creatures(MatchId(*b"undying-runtime1"), &cards, SUBJECT, BEARS);
    driver.enter_main(&mut engine);
    driver.checkpoint(&engine);
    driver.commit(
        &mut engine,
        PlayerId(1),
        MagicCommand::ActivateAbility {
            activation: AbilityActivation {
                source: subject,
                ability_ordinal: 1,
            },
        },
    );
    driver.checkpoint(&engine);
    driver.resolve(&mut engine);
    let returned = object_in(&engine, None, ZoneKind::Battlefield, SUBJECT);
    assert_ne!(subject, returned);
    let current = engine.current_characteristics(returned).unwrap();
    assert_eq!(current.power.unwrap().get(), 3);
    assert_eq!(current.toughness.unwrap().get(), 3);
    assert_eq!(
        engine.state.objects().get(returned).unwrap().counters[&super::PLUS_ONE_PLUS_ONE_COUNTER]
            .get(),
        1
    );
    driver.resolve(&mut engine);
    driver.commit(
        &mut engine,
        PlayerId(1),
        MagicCommand::ActivateAbility {
            activation: AbilityActivation {
                source: returned,
                ability_ordinal: 1,
            },
        },
    );
    assert!(
        engine
            .objects_in(engine.location(ZoneKind::Battlefield, None))
            .iter()
            .all(|object| *object != returned)
    );
    assert_eq!(
        engine
            .objects_in(engine.location(ZoneKind::Stack, None))
            .len(),
        1
    );
    driver.checkpoint(&engine);
    driver.resolve(&mut engine);
    let dead = object_in(&engine, Some(PlayerId(1)), ZoneKind::Graveyard, SUBJECT);
    assert_ne!(dead, returned);
}

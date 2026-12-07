use vizier_content_magic::CounterKind;
use vizier_core::{CheckedI64, MatchId, ObjectId, PlayerId};
use vizier_rules::{DurationCondition, DurationObject};

use super::{
    MagicEngine, MagicOutcome, source_counter,
    test_support::{self, Driver},
};
use crate::state::{
    Duration, EffectKind, MagicEventKind, ObjectReference, ObjectRole, RuleTag, RulesSource,
    ZoneKind,
};

fn commit(engine: &mut MagicEngine, driver: &mut Driver, events: Vec<MagicEventKind>) {
    let outcome = engine.commit(
        driver.meta(engine, PlayerId(1)),
        RulesSource::Rule(RuleTag(997)),
        events,
    );
    assert!(matches!(outcome, MagicOutcome::Committed(_)), "{outcome:?}");
    driver.next_command += 1;
}

fn change(
    engine: &mut MagicEngine,
    driver: &mut Driver,
    object: ObjectId,
    counter: CounterKind,
    amount: i64,
) {
    let mut events = Vec::new();
    source_counter::change(
        &*engine,
        &ObjectReference::Live(object),
        counter.runtime_tag(),
        amount,
        &mut events,
    )
    .unwrap();
    commit(engine, driver, events);
}

fn board(
    counter: CounterKind,
    object: DurationObject,
) -> (MagicEngine, Driver, ObjectId, ObjectId) {
    let (mut engine, _, mut driver, first, _) = test_support::setup_battlefield(
        MatchId([97; 16]),
        test_support::CARDS,
        &[test_support::BEARS, test_support::BEARS],
        &[],
    );
    let (origin, target) = (first[0], first[1]);
    change(&mut engine, &mut driver, target, counter, 2);
    let effect_id = engine
        .state
        .effects()
        .next_ids_with_limit(1, super::MAXIMUM_LIVE_ARENA_ENTRIES)
        .unwrap()[0];
    let MagicEventKind::EffectCreated(mut effect) = engine.rules_query().pump_effect(
        effect_id,
        &ObjectReference::Live(origin),
        PlayerId(1),
        super::query::CORE_SPELL_PROGRAM,
        target,
        (3, 3),
    ) else {
        panic!("pump effect");
    };
    // The original ability source and the object bounding the duration differ.
    // Removing the former must not end the latter's counter-bounded effect.
    effect.duration = Duration::WhileSource(ObjectReference::Live(target));
    let EffectKind::Continuous(continuous) = &mut effect.kind else {
        panic!("continuous effect");
    };
    continuous.duration_conditions = vec![DurationCondition::ObjectHasCounter { object, counter }];
    commit(
        &mut engine,
        &mut driver,
        vec![MagicEventKind::EffectCreated(effect)],
    );
    assert_power(&engine, target, 5);
    (engine, driver, origin, target)
}

fn assert_power(engine: &MagicEngine, target: ObjectId, power: i64) {
    assert_eq!(
        engine.current_characteristics(target).unwrap().power,
        Some(CheckedI64::new(power))
    );
}

fn expire(counter: CounterKind, object: DurationObject) -> MagicEngine {
    let (mut engine, mut driver, origin, target) = board(counter, object);
    test_support::move_to_zone(
        &mut engine,
        origin,
        ZoneKind::Graveyard,
        Some(PlayerId(1)),
        ObjectRole::ZoneCard,
        900,
    );
    assert_power(&engine, target, 5);
    let unrelated = if counter == CounterKind::Charge {
        CounterKind::Mire
    } else {
        CounterKind::Charge
    };
    change(&mut engine, &mut driver, target, unrelated, 1);
    change(&mut engine, &mut driver, target, unrelated, -1);
    assert_power(&engine, target, 5);
    change(&mut engine, &mut driver, target, counter, -1);
    assert_power(&engine, target, 5);
    change(&mut engine, &mut driver, target, counter, -1);
    assert_power(&engine, target, 2);
    change(&mut engine, &mut driver, target, counter, 2);
    assert_power(&engine, target, 2);
    engine
}

#[test]
fn counter_duration_ends_once_without_following_the_ability_source() {
    for counter in [CounterKind::Mire, CounterKind::Charge, CounterKind::Ice] {
        for object in [DurationObject::Source, DurationObject::Affected] {
            expire(counter, object);
        }
    }
}

#[test]
fn counter_duration_compatibility_replays_expiration() {
    for counter in [CounterKind::Mire, CounterKind::Charge] {
        let engine = expire(counter, DurationObject::Affected);
        assert_eq!(
            MagicEngine::production_replay(engine.initial_state().clone(), engine.batches())
                .unwrap(),
            engine.state
        );
    }
}

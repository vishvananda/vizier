use super::*;
use crate::game::{evaluator::RuntimeQueries, test_support};
use crate::state::ObjectRole;
use vizier_core::{CheckedI64, MatchId};

pub(crate) fn count_uses_current_control_type_counter_kind_and_phasing() {
    let (mut engine, _, _, first, second) = test_support::setup_battlefield(
        MatchId([98; 16]),
        test_support::CARDS,
        &[
            test_support::BEARS,
            test_support::BEARS,
            test_support::MOUNTAIN,
        ],
        &[test_support::BEARS],
    );
    let plus_one = CounterKind::PlusOnePlusOne;
    let plus_two = CounterKind::PlusTwoPlusTwo;
    let counter_id = crate::game::source_counter::kind_id(plus_one);
    for (object, amount) in [(first[0], 3), (first[1], 1), (first[2], 1), (second[0], 1)] {
        engine
            .state
            .objects_mut()
            .get_mut(object)
            .unwrap()
            .counters
            .insert(counter_id, CheckedI64::new(amount));
    }
    assert_eq!(
        count(engine.rules_query(), PlayerId(1), plus_one.runtime_tag()).unwrap(),
        2
    );
    assert_eq!(
        count(engine.rules_query(), PlayerId(2), plus_one.runtime_tag()).unwrap(),
        1
    );
    assert_eq!(
        count(engine.rules_query(), PlayerId(1), plus_two.runtime_tag()).unwrap(),
        0
    );
    assert_eq!(
        RuntimeQueries::controlled_creatures_with_counter_count(
            &engine.rules_query(),
            PlayerId(1),
            plus_one.runtime_tag()
        ),
        Some(2)
    );
    assert!(count(engine.rules_query(), PlayerId(1), -1).is_err());
    assert!(count(engine.rules_query(), PlayerId(99), plus_one.runtime_tag()).is_err());
    let object = engine.state.objects_mut().get_mut(first[1]).unwrap();
    let ObjectRole::Permanent(permanent) = &mut object.role else {
        panic!("permanent");
    };
    permanent.phased_out = true;
    assert!(!has_counter(object, plus_one));
    assert_eq!(
        count(engine.rules_query(), PlayerId(1), plus_one.runtime_tag()).unwrap(),
        1
    );
    let object = engine.state.objects_mut().get_mut(first[0]).unwrap();
    object.counters.remove(&counter_id);
    assert!(!has_counter(object, plus_one));
    assert_eq!(
        count(engine.rules_query(), PlayerId(1), plus_one.runtime_tag()).unwrap(),
        0
    );
}

#[test]
fn counted_creatures_forget_departed_incarnations() {
    use crate::game::test_support::move_to_zone;
    let (mut engine, _, _, objects, _) = test_support::setup_battlefield(
        MatchId([99; 16]),
        test_support::CARDS,
        &[test_support::BEARS, test_support::BEARS],
        &[],
    );
    let counter = CounterKind::PlusOnePlusOne;
    let counter_id = crate::game::source_counter::kind_id(counter);
    let outcome = engine.commit(
        crate::game::MagicCommandMeta {
            match_id: engine.match_id(),
            command_id: vizier_core::ClientCommandId(1),
            actor: vizier_core::ActorId(1),
            player: PlayerId(1),
            base_revision: engine.state.revision,
            origin: crate::CommandOrigin::System,
        },
        crate::state::RulesSource::Rule(crate::state::RuleTag(999)),
        objects
            .iter()
            .map(
                |object| crate::state::MagicEventKind::ObjectCounterChanged {
                    object: *object,
                    kind: counter_id,
                    before: 0.into(),
                    after: 1.into(),
                    by: None,
                },
            )
            .collect(),
    );
    assert!(matches!(outcome, crate::game::MagicOutcome::Committed(_)));
    let read = |engine: &crate::game::MagicEngine| {
        count(engine.rules_query(), PlayerId(1), counter.runtime_tag()).unwrap()
    };
    assert_eq!(read(&engine), 2);
    let departed = objects[0];
    let role = engine.state.objects().get(departed).unwrap().role.clone();
    move_to_zone(
        &mut engine,
        departed,
        ZoneKind::Hand,
        Some(PlayerId(1)),
        ObjectRole::ZoneCard,
        2,
    );
    assert_eq!(read(&engine), 1);
    assert!(engine.state.objects().get(departed).is_none());
    let hand = engine
        .rules_query()
        .objects_in(engine.location(ZoneKind::Hand, Some(PlayerId(1))))
        .to_vec();
    let returned = *hand.last().unwrap();
    move_to_zone(&mut engine, returned, ZoneKind::Battlefield, None, role, 3);
    assert_eq!(
        read(&engine),
        1,
        "returning creates an uncountered incarnation"
    );
    let restored = crate::game::MagicEngine::from_serialization_record(
        engine.card_pack().clone(),
        engine.serialization_record(),
    )
    .unwrap();
    assert_eq!(read(&restored), 1);
}

#[test]
fn named_counter_predicates_read_exact_quantities_and_survive_restore() {
    use crate::game::evaluator::predicate_holds as holds;
    use crate::state::ObjectReference;
    use vizier_rules::{IntegerComparison, ObjectPredicate};
    let (mut engine, _, _, first, _) = test_support::setup_battlefield(
        MatchId([100; 16]),
        test_support::CARDS,
        &[
            test_support::BEARS,
            test_support::BEARS,
            test_support::BEARS,
        ],
        &[],
    );
    let counter = crate::game::source_counter::kind_id(CounterKind::PlusOnePlusOne);
    let wrong = crate::game::source_counter::kind_id(CounterKind::PlusTwoPlusTwo);
    let outcome = engine.commit(
        crate::game::MagicCommandMeta {
            match_id: engine.match_id(),
            command_id: vizier_core::ClientCommandId(1),
            actor: vizier_core::ActorId(1),
            player: PlayerId(1),
            base_revision: engine.state.revision,
            origin: crate::CommandOrigin::System,
        },
        crate::state::RulesSource::Rule(crate::state::RuleTag(999)),
        [
            (first[0], counter, 3_i64),
            (first[1], counter, 1),
            (first[2], wrong, 3),
        ]
        .into_iter()
        .map(
            |(object, kind, amount)| crate::state::MagicEventKind::ObjectCounterChanged {
                object,
                kind,
                before: 0.into(),
                after: amount.into(),
                by: None,
            },
        )
        .collect(),
    );
    assert!(matches!(outcome, crate::game::MagicOutcome::Committed(_)));
    let predicate = ObjectPredicate::CounterCount {
        kind: Some(CounterKind::PlusOnePlusOne),
        comparison: IntegerComparison::GreaterThanOrEqual,
        value: 2,
    };
    let check = |engine: &crate::game::MagicEngine| {
        first
            .iter()
            .map(|id| {
                holds(
                    &engine.rules_query(),
                    &ObjectReference::Live(*id),
                    &predicate,
                    &[],
                    &[],
                )
                .unwrap()
            })
            .collect::<Vec<_>>()
    };
    assert_eq!(check(&engine), [true, false, false]);
    let restored = crate::game::MagicEngine::from_serialization_record(
        engine.card_pack().clone(),
        engine.serialization_record(),
    )
    .unwrap();
    assert_eq!(check(&restored), [true, false, false]);

    test_support::move_to_zone(
        &mut engine,
        first[0],
        ZoneKind::Graveyard,
        Some(PlayerId(1)),
        ObjectRole::ZoneCard,
        2,
    );
    let last_known = engine
        .state
        .last_known
        .iter()
        .find(|(_, record)| record.object.id == first[0])
        .expect("departed object's last known state")
        .0;
    assert!(
        holds(
            &engine.rules_query(),
            &ObjectReference::LastKnown(last_known),
            &predicate,
            &[],
            &[]
        )
        .unwrap()
    );
}

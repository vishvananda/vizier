use super::*;
use crate::state::{Duration, ObjectReference, TurnIdRef, duration_active};

fn initial(churn: bool) -> (MagicEngine, ObjectId) {
    let mut engine = super::references::setup_with_growth(churn, false)
        .finish()
        .unwrap();
    let definition = engine.pack.id_for_name("Prodigal Sorcerer").unwrap();
    let object = *engine
        .objects_in(engine.location(ZoneKind::Battlefield, None))
        .iter()
        .find(|object| engine.card_definition(**object) == Some(definition))
        .unwrap();
    tap(&mut engine, object, true);
    (engine, object)
}

fn tap(engine: &mut MagicEngine, object: ObjectId, tapped: bool) {
    let ObjectRole::Permanent(before) = engine.rules_query().object(object).unwrap().role.clone()
    else {
        panic!("permanent");
    };
    let mut after = before.clone();
    after.set_tapped(tapped, engine.state.next_timestamp);
    commit(
        engine,
        MagicEventKind::PermanentChanged {
            object,
            before,
            after,
            tapped_by: None,
        },
    );
}

fn epoch(engine: &MagicEngine, object: ObjectId) -> crate::state::Timestamp {
    let ObjectRole::Permanent(value) = &engine.rules_query().object(object).unwrap().role else {
        panic!("permanent");
    };
    value.tap_state_epoch
}

#[test]
fn duration_mapping_keeps_tap_interval_expired_after_retapping() {
    let (original, source) = initial(false);
    let (mut local, object) = initial(true);
    let duration = Duration::WhileSourceRemainsTapped {
        source: ObjectReference::Live(source),
        tap_state_epoch: epoch(&original, source),
    };
    let mapped: Duration = duration
        .try_map_references(
            |reference| {
                assert_eq!(*reference, ObjectReference::Live(source));
                Ok::<_, ()>(ObjectReference::Live(object))
            },
            |time| {
                assert_eq!(*time, epoch(&original, source));
                Ok(epoch(&local, object))
            },
            |_| panic!("no event anchor"),
            |_, _, _| panic!("no turn anchor"),
        )
        .unwrap();
    assert!(duration_active(&original.state, &duration));
    assert!(duration_active(&local.state, &mapped));
    tap(&mut local, object, false);
    assert!(!duration_active(&local.state, &mapped));
    tap(&mut local, object, true);
    assert!(!duration_active(&local.state, &mapped));
    assert!(duration_active(&original.state, &duration));
}

#[test]
fn duration_mapping_preserves_remaining_event_distance_during_real_mutations() {
    let (mut original, source) = initial(false);
    let (mut local, object) = initial(true);
    let original_now = original.state.next_event;
    let local_now = local.state.next_event;
    let duration: Duration = Duration::UntilEvent(vizier_core::EventSeq(original_now.0 + 3));
    let mapped: Duration = duration
        .try_map_references(
            |_| panic!("no object"),
            |_| panic!("no timestamp"),
            |deadline| {
                Ok::<_, ()>(vizier_core::EventSeq(
                    local_now.0 + deadline.0 - original_now.0,
                ))
            },
            |_, _, _| -> Result<TurnIdRef, ()> { panic!("no turn") },
        )
        .unwrap();
    assert!(duration_active(&original.state, &duration));
    for index in 0..8 {
        tap(&mut original, source, index % 2 == 1);
        tap(&mut local, object, index % 2 == 1);
        assert_eq!(
            duration_active(&original.state, &duration),
            duration_active(&local.state, &mapped)
        );
    }
    assert!(!duration_active(&original.state, &duration));
}

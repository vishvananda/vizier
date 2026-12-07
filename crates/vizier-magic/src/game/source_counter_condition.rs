//! Counter conditions read the source incarnation, including departure LKI.
use super::query::RulesQuery;
use crate::state::ObjectReference;
use vizier_content_magic::CounterKind;

pub(super) fn holds(query: RulesQuery<'_>, source: &ObjectReference, counter: CounterKind) -> bool {
    query.reference_object(source).is_some_and(|object| {
        object
            .counters
            .get(&super::source_counter::kind_id(counter))
            .is_none_or(|count| count.get() == 0)
    })
}

#[cfg(test)]
pub(in crate::game) mod tests {
    use super::*;
    use crate::game::test_support::{self, move_to_zone};
    use crate::state::{ObjectRole, ZoneKind};
    use vizier_core::{MatchId, PlayerId};

    pub(in crate::game) fn source_counter_condition_preserves_departure_counters_in_lki() {
        for (index, counter) in [
            CounterKind::MinusOneMinusOne,
            CounterKind::PlusOnePlusOne,
            CounterKind::Charge,
        ]
        .into_iter()
        .enumerate()
        {
            let (mut engine, _, _, objects, _) = test_support::setup_battlefield(
                MatchId([79; 16]),
                test_support::CARDS,
                &[test_support::BEARS],
                &[],
            );
            let source = objects[0];
            engine
                .state
                .objects_mut()
                .get_mut(source)
                .unwrap()
                .counters
                .insert(crate::game::source_counter::kind_id(counter), 1.into());
            let expected = counter != CounterKind::MinusOneMinusOne;
            assert_eq!(
                holds(
                    engine.rules_query(),
                    &ObjectReference::Live(source),
                    CounterKind::MinusOneMinusOne
                ),
                expected
            );
            move_to_zone(
                &mut engine,
                source,
                ZoneKind::Graveyard,
                Some(PlayerId(1)),
                ObjectRole::ZoneCard,
                800 + index as u64,
            );
            let known = engine.state.last_known.latest_for(source).unwrap();
            let graveyard =
                engine.objects_in(engine.location(ZoneKind::Graveyard, Some(PlayerId(1))))[0];
            assert!(
                engine
                    .state
                    .objects()
                    .get(graveyard)
                    .unwrap()
                    .counters
                    .is_empty()
            );
            assert_eq!(
                holds(
                    engine.rules_query(),
                    &ObjectReference::LastKnown(known),
                    CounterKind::MinusOneMinusOne
                ),
                expected
            );
            assert!(holds(
                engine.rules_query(),
                &ObjectReference::Live(graveyard),
                CounterKind::MinusOneMinusOne
            ));
        }
    }
}

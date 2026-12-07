//! CR 122.8 copies the exact departed incarnation's inventory in one placement.
use std::collections::BTreeMap;

use crate::state::{GameInt, MagicEventKind, ObjectReference, ObjectRole, TargetRef};

use super::{EngineFault, query::RulesQuery, source_counter::object_counter_change};

pub(super) fn plan(
    query: RulesQuery<'_>,
    donor: &ObjectReference,
    destination: &TargetRef,
    maximum: u16,
    mutations: &mut Vec<MagicEventKind>,
) -> Result<(), EngineFault> {
    let TargetRef::Object(destination) = destination else {
        return Err(EngineFault::ProgramEvaluation);
    };
    let Some(recipient) = query.object(*destination).filter(
        |object| matches!(&object.role, ObjectRole::Permanent(permanent) if !permanent.phased_out),
    ) else {
        // The announced recipient must still be the same live permanent.
        return Ok(());
    };
    let counters = &departed_permanent(query, donor)
        .ok_or(EngineFault::ProgramEvaluation)?
        .counters;
    if counters.len() > usize::from(maximum) {
        return Err(EngineFault::ProgramEvaluation);
    }
    if counters.is_empty() {
        return Ok(());
    }

    // Each kind is unique in the donor. Index earlier proposals once, then
    // stage a single ordered batch without rewriting either counter bag.
    let proposed = mutations
        .iter()
        .filter_map(|event| match event {
            MagicEventKind::ObjectCounterChanged {
                object,
                kind,
                after,
                ..
            } if object == destination => Some((*kind, *after)),
            _ => None,
        })
        .collect::<BTreeMap<_, _>>();
    let mut placements = Vec::with_capacity(counters.len());
    for (&kind, &amount) in counters {
        let before = proposed
            .get(&kind)
            .or_else(|| recipient.counters.get(&kind))
            .copied()
            .unwrap_or(GameInt::ZERO);
        placements.extend(object_counter_change(
            *destination,
            kind,
            before,
            amount,
            std::iter::empty(),
        )?);
    }
    mutations.extend(placements);
    Ok(())
}

/// Fetch the immutable battlefield incarnation used by both guard and transfer.
pub(super) fn departed_permanent<'a>(
    query: RulesQuery<'a>,
    donor: &ObjectReference,
) -> Option<&'a crate::state::ObjectState> {
    let ObjectReference::LastKnown(id) = donor else {
        return None;
    };
    let object = &query.last_known(*id)?.object;
    (matches!(&object.role, ObjectRole::Permanent(permanent) if !permanent.phased_out)
        && query.object(object.id).is_none())
    .then_some(object)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::game::test_support::{self, move_to_zone};
    use crate::state::{CounterKindId, ZoneKind};
    use vizier_core::{MatchId, PlayerId};

    #[test]
    fn refuses_an_oversized_bag_before_placing_and_supports_unregistered_kinds() {
        let (mut engine, _, _, objects, _) = test_support::setup_battlefield(
            MatchId([122; 16]),
            test_support::CARDS,
            &[test_support::BEARS, test_support::BEARS],
            &[],
        );
        let [donor, recipient] = objects.as_slice() else {
            panic!("two permanents");
        };
        let first = CounterKindId(99);
        let second = CounterKindId(100);
        engine.state.objects_mut().get_mut(*donor).unwrap().counters =
            [(second, 3.into()), (first, 2.into())].into();
        move_to_zone(
            &mut engine,
            *donor,
            ZoneKind::Graveyard,
            Some(PlayerId(1)),
            ObjectRole::ZoneCard,
            500,
        );
        let old = ObjectReference::LastKnown(engine.state.last_known.latest_for(*donor).unwrap());
        let recipient = TargetRef::Object(*recipient);
        let mut events = Vec::new();
        assert_eq!(
            plan(engine.rules_query(), &old, &recipient, 1, &mut events),
            Err(EngineFault::ProgramEvaluation)
        );
        assert!(events.is_empty());
        plan(engine.rules_query(), &old, &recipient, 2, &mut events).unwrap();
        let changes = events
            .into_iter()
            .map(|event| match event {
                MagicEventKind::ObjectCounterChanged { kind, after, .. } => (kind, after.get()),
                other => panic!("unexpected event {other:?}"),
            })
            .collect::<Vec<_>>();
        assert_eq!(changes, [(first, 2), (second, 3)]);
    }
}

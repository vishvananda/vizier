//! CR 122.8 and 701.10e put a donor's whole inventory on one permanent in one
//! placement. A departed donor supplies its last known counters (608.2h). A
//! donor that is also the recipient gets each kind doubled.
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
    let Some(counters) = donor_counters(query, donor)? else {
        return Ok(());
    };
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

/// One more counter of each kind that a permanent or a player has (rules
/// 122.1 and 608.2h). A recipient that has left gets nothing.
pub(super) fn plan_another(
    query: RulesQuery<'_>,
    game: crate::state::GameInstanceId,
    recipient: &TargetRef,
    mutations: &mut Vec<MagicEventKind>,
) -> Result<(), EngineFault> {
    match recipient {
        TargetRef::Object(object) => {
            let Some(held) = query.object(*object).filter(
                |held| matches!(&held.role, ObjectRole::Permanent(permanent) if !permanent.phased_out),
            ) else {
                return Ok(());
            };
            for (&kind, &before) in &held.counters {
                if before.get() > 0 {
                    mutations.extend(object_counter_change(
                        *object,
                        kind,
                        before,
                        1.into(),
                        std::iter::empty(),
                    )?);
                }
            }
            Ok(())
        }
        // No announcement targets a team.
        TargetRef::Team(_) => Err(EngineFault::ProgramEvaluation),
        TargetRef::Player(player) => {
            let Some(held) = query.active_game().players.get(player) else {
                return Ok(());
            };
            for (&kind, &before) in &held.counters {
                if before.get() > 0 {
                    mutations.push(MagicEventKind::PlayerCounterChanged {
                        game,
                        player: *player,
                        kind,
                        before,
                        after: before
                            .checked_add(1.into())
                            .map_err(|_| EngineFault::ProgramEvaluation)?,
                    });
                }
            }
            Ok(())
        }
    }
}

/// The counters that the donor has, or had when it left the battlefield. A
/// phased-out donor has none that the game can see.
fn donor_counters<'a>(
    query: RulesQuery<'a>,
    donor: &ObjectReference,
) -> Result<Option<&'a crate::state::CounterBag>, EngineFault> {
    let ObjectReference::Live(id) = donor else {
        return departed_permanent(query, donor)
            .map(|object| Some(&object.counters))
            .ok_or(EngineFault::ProgramEvaluation);
    };
    if let Some(object) = query.object(*id) {
        return Ok(matches!(
            &object.role,
            ObjectRole::Permanent(permanent) if !permanent.phased_out
        )
        .then_some(&object.counters));
    }
    let Some(last) = query.latest_last_known(*id) else {
        return Ok(None);
    };
    departed_permanent(query, &ObjectReference::LastKnown(last))
        .map(|object| Some(&object.counters))
        .ok_or(EngineFault::ProgramEvaluation)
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

    fn changes(events: Vec<MagicEventKind>) -> Vec<(CounterKindId, i64)> {
        events
            .into_iter()
            .map(|event| match event {
                MagicEventKind::ObjectCounterChanged { kind, after, .. } => (kind, after.get()),
                other => panic!("unexpected event {other:?}"),
            })
            .collect()
    }

    #[test]
    fn a_live_donor_doubles_itself_and_a_departed_one_gives_its_last_counters() {
        let (mut engine, _, _, objects, _) = test_support::setup_battlefield(
            MatchId([123; 16]),
            test_support::CARDS,
            &[test_support::BEARS, test_support::BEARS],
            &[],
        );
        let [donor, recipient] = objects.as_slice() else {
            panic!("two permanents");
        };
        let kind = CounterKindId(99);
        engine.state.objects_mut().get_mut(*donor).unwrap().counters = [(kind, 3.into())].into();
        let live = ObjectReference::Live(*donor);
        let mut events = Vec::new();
        plan(
            engine.rules_query(),
            &live,
            &TargetRef::Object(*donor),
            1,
            &mut events,
        )
        .unwrap();
        assert_eq!(changes(events), [(kind, 6)]);

        move_to_zone(
            &mut engine,
            *donor,
            ZoneKind::Graveyard,
            Some(PlayerId(1)),
            ObjectRole::ZoneCard,
            500,
        );
        let mut events = Vec::new();
        plan(
            engine.rules_query(),
            &live,
            &TargetRef::Object(*recipient),
            1,
            &mut events,
        )
        .unwrap();
        assert_eq!(changes(events), [(kind, 3)]);
    }
}

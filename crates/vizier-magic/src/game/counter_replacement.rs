//! Counters that make a replacement or prevention effect by themselves. All
//! counters of one kind on a permanent make one effect (CR 122.1c, 122.1d and
//! 122.1h). Each destroy, damage, untap or move event reads the permanent's own
//! counters one time and does not look at other permanents.
//!
//! - Shield: a destroy effect removes one counter instead. Damage to the
//!   permanent is prevented and one counter is removed.
//! - Stun: an untap removes one counter instead.
//! - Finality: a move from the battlefield to a graveyard exiles instead. The
//!   owner of that event, `damage_death_replacement`, offers the replacement.
#![forbid(clippy::wildcard_enum_match_arm)]

use std::collections::BTreeMap;

use super::query::RulesQuery;
use super::{EngineFault, source_counter::kind_id};
use crate::state::{CounterKindId, DamageEvent, DamageRecipient, GameInt, MagicEventKind};
use vizier_content_magic::CounterKind;
use vizier_core::ObjectId;
use vizier_engine::counter_state::{CounterStateAccess, CounterStateChange, plan};

pub(super) fn count(query: RulesQuery<'_>, object: ObjectId, counter: CounterKind) -> GameInt {
    query
        .object(object)
        .and_then(|object| object.counters.get(&kind_id(counter)))
        .copied()
        .unwrap_or(GameInt::ZERO)
}

pub(super) fn has(query: RulesQuery<'_>, object: ObjectId, counter: CounterKind) -> bool {
    count(query, object, counter) > GameInt::ZERO
}

struct Subject {
    tapped: bool,
    count: GameInt,
}
impl CounterStateAccess for Subject {
    fn current_state(&self) -> bool {
        self.tapped
    }
    fn counter_count(&self) -> GameInt {
        self.count
    }
}

/// Stun replaces each actual untap with the removal of one counter.
pub(super) fn untap_replacement(
    query: RulesQuery<'_>,
    object: ObjectId,
    tapped: bool,
    requested: bool,
    pending: &[MagicEventKind],
) -> Option<MagicEventKind> {
    let kind = kind_id(CounterKind::Stun);
    let count = pending
        .iter()
        .rev()
        .find_map(|event| {
            let MagicEventKind::ObjectCounterChanged {
                object: changed,
                kind: changed_kind,
                after,
                ..
            } = event
            else {
                return None;
            };
            (*changed == object && *changed_kind == kind).then_some(*after)
        })
        .unwrap_or_else(|| count(query, object, CounterKind::Stun));
    match plan(&Subject { tapped, count }, requested, false) {
        CounterStateChange::Counter { before, after } => {
            Some(MagicEventKind::ObjectCounterChanged {
                object,
                kind,
                before,
                after,
                by: None,
            })
        }
        CounterStateChange::Unchanged | CounterStateChange::State(_) => None,
    }
}

/// The counter removal that replaces one destruction by an effect.
pub(super) fn destruction_replacement(
    query: RulesQuery<'_>,
    object: ObjectId,
) -> Result<MagicEventKind, EngineFault> {
    let before = count(query, object, CounterKind::Shield);
    if before <= GameInt::ZERO {
        return Err(EngineFault::InvalidInFlightChoices);
    }
    let after = before
        .checked_sub(GameInt::new(1))
        .map_err(|_| EngineFault::ProgramEvaluation)?;
    Ok(MagicEventKind::ObjectCounterChanged {
        object,
        kind: kind_id(CounterKind::Shield),
        before,
        after,
        by: None,
    })
}

/// Prevent all damage that one damage event deals to this permanent, from all
/// its sources, and remove one shield counter. Damage that cannot be prevented
/// is dealt, but the counter is still removed (CR 615.12).
pub(super) fn prevent_damage(
    query: &RulesQuery<'_>,
    object: ObjectId,
    damage: &mut DamageEvent,
    changes: &mut BTreeMap<(ObjectId, CounterKindId), (GameInt, GameInt)>,
) -> Result<(), EngineFault> {
    let before = count(*query, object, CounterKind::Shield);
    let entry = changes
        .entry((object, kind_id(CounterKind::Shield)))
        .or_insert((before, before));
    if entry.1 <= GameInt::ZERO {
        return Err(EngineFault::ProgramEvaluation);
    }
    entry.1 = entry
        .1
        .checked_sub(GameInt::new(1))
        .map_err(|_| EngineFault::ProgramEvaluation)?;
    let protected = super::rule_query_effect::restricts_object(
        query,
        super::rule_query_effect::CANT_PREVENT_OR_REDIRECT_DAMAGE_TO_OBJECT,
        object,
    );
    for assignment in &mut damage.assignments {
        let unpreventable = protected
            || super::damage_prevention_prohibition::holds_for(
                query,
                &assignment.source,
                assignment.combat,
            )
            || super::damage_interception_policy::forbids_creature_interception(
                query,
                &assignment.source,
            ) && super::damage_interception_policy::is_creature(query, object)?;
        if !unpreventable {
            assignment.recipients.retain(|recipient| match recipient {
                DamageRecipient::Object {
                    object: recipient, ..
                } => *recipient != object,
                DamageRecipient::Player { .. } => true,
            });
        }
    }
    Ok(())
}

#[cfg(test)]
pub(crate) mod tests {
    use crate::game::{
        payment::ManaSourcePaymentPlan, source_counter, test_support, trigger_tapped,
    };
    use crate::state::{GameInt, MagicEventKind, ObjectReference, TargetRef};
    use vizier_core::MatchId;

    pub(crate) fn stun_uses_pending_counter_totals_and_never_replaces_a_tap_or_noop() {
        let (engine, _, _, subjects, _) = test_support::setup_battlefield(
            MatchId([87; 16]),
            test_support::CARDS,
            &[test_support::BEARS],
            &[],
        );
        let object = subjects[0];
        let kind = source_counter::kind_id(vizier_content_magic::CounterKind::Stun);
        let mut plan = ManaSourcePaymentPlan::default();
        source_counter::change(
            &engine,
            &ObjectReference::Live(object),
            vizier_content_magic::CounterKind::Stun.runtime_tag(),
            2,
            &mut plan.mutations,
        )
        .unwrap();
        assert!(
            trigger_tapped::mutation(
                engine.rules_query(),
                Some(&plan),
                &TargetRef::Object(object),
                false
            )
            .unwrap()
            .is_none()
        );
        let tap = trigger_tapped::mutation(
            engine.rules_query(),
            Some(&plan),
            &TargetRef::Object(object),
            true,
        )
        .unwrap()
        .unwrap();
        assert!(matches!(&tap, MagicEventKind::PermanentChanged { after, .. } if after.tapped));
        plan.mutations.push(tap);
        for expected in [1, 0] {
            let event = trigger_tapped::mutation(
                engine.rules_query(),
                Some(&plan),
                &TargetRef::Object(object),
                false,
            )
            .unwrap()
            .unwrap();
            assert!(
                matches!(&event, MagicEventKind::ObjectCounterChanged { object: target, kind: k, before, after, .. } if *target == object && *k == kind && *before == GameInt::new(expected + 1) && *after == GameInt::new(expected))
            );
            plan.mutations.push(event);
        }
        let untap = trigger_tapped::mutation(
            engine.rules_query(),
            Some(&plan),
            &TargetRef::Object(object),
            false,
        )
        .unwrap()
        .unwrap();
        assert!(matches!(untap, MagicEventKind::PermanentChanged { after, .. } if !after.tapped));
    }
}

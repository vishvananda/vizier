//! Stun replaces each actual untap with removal of one counter (CR 122.1d).
use super::query::RulesQuery;
use crate::state::{GameInt, MagicEventKind};
use vizier_core::ObjectId;
use vizier_engine::counter_state::{CounterStateAccess, CounterStateChange, plan};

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

pub(super) fn count(query: RulesQuery<'_>, object: ObjectId) -> GameInt {
    let kind = super::source_counter::kind_id(vizier_content_magic::CounterKind::Stun);
    query
        .object(object)
        .and_then(|object| object.counters.get(&kind))
        .copied()
        .unwrap_or(GameInt::ZERO)
}

pub(super) fn replacement(
    query: RulesQuery<'_>,
    object: ObjectId,
    tapped: bool,
    requested: bool,
    pending: &[MagicEventKind],
) -> Option<MagicEventKind> {
    let kind = super::source_counter::kind_id(vizier_content_magic::CounterKind::Stun);
    let count = pending
        .iter()
        .rev()
        .find_map(|event| match event {
            MagicEventKind::ObjectCounterChanged {
                object: changed,
                kind: changed_kind,
                after,
                ..
            } if *changed == object && *changed_kind == kind => Some(*after),
            _ => None,
        })
        .unwrap_or_else(|| count(query, object));
    match plan(&Subject { tapped, count }, requested, false) {
        CounterStateChange::Counter { before, after } => {
            Some(MagicEventKind::ObjectCounterChanged {
                object,
                kind,
                before,
                after,
            })
        }
        CounterStateChange::Unchanged | CounterStateChange::State(_) => None,
    }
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
                matches!(&event, MagicEventKind::ObjectCounterChanged { object: target, kind: k, before, after } if *target == object && *k == kind && *before == GameInt::new(expected + 1) && *after == GameInt::new(expected))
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

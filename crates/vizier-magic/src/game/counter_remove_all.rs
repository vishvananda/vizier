//! Magic routes each removal through its counter event owner.
use super::{EngineFault, MagicEngine};
use crate::state::{
    CounterKindId, GameInt, MagicEventKind, ObjectReference, ObjectRole, TargetRef,
};
use vizier_engine::remove_all_counters::{RemoveAllCountersHooks, remove_all_counters};

struct Hooks<'a> {
    engine: &'a MagicEngine,
    target: &'a TargetRef,
    mutations: &'a mut Vec<MagicEventKind>,
}

impl Hooks<'_> {
    fn object(&self) -> Option<vizier_core::ObjectId> {
        match self.target {
            TargetRef::Object(object) => Some(*object),
            TargetRef::Player(_) | TargetRef::Team(_) => None,
        }
    }
}

impl RemoveAllCountersHooks for Hooks<'_> {
    type Error = EngineFault;

    fn subject_available(&self) -> bool {
        self.object().is_some_and(|object| {
            self.engine.rules_query().object(object).is_some_and(|state| {
                matches!(&state.role, ObjectRole::Permanent(permanent) if !permanent.phased_out)
            })
        })
    }

    fn counter_kinds(&self) -> Vec<CounterKindId> {
        let Some(object) = self.object() else {
            return Vec::new();
        };
        let mut kinds = self
            .engine
            .rules_query()
            .object(object)
            .map(|state| state.counters.keys().copied().collect::<Vec<_>>())
            .unwrap_or_default();
        kinds.extend(self.mutations.iter().filter_map(|event| {
            let MagicEventKind::ObjectCounterChanged {
                object: changed,
                kind,
                ..
            } = event
            else {
                return None;
            };
            (*changed == object).then_some(*kind)
        }));
        kinds
    }

    fn counter_count(&self, kind: CounterKindId) -> i64 {
        let Some(object) = self.object() else {
            return 0;
        };
        self.mutations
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
                (*changed == object && *changed_kind == kind).then_some(after.get())
            })
            .or_else(|| {
                self.engine
                    .rules_query()
                    .object(object)
                    .and_then(|state| state.counters.get(&kind).copied())
                    .map(GameInt::get)
            })
            .unwrap_or(0)
    }

    fn remove(&mut self, kind: CounterKindId, amount: i64) -> Result<(), EngineFault> {
        let Some(object) = self.object() else {
            return Ok(());
        };
        super::source_counter::change_kind(
            self.engine.rules_query(),
            &ObjectReference::Live(object),
            kind,
            -amount,
            self.mutations,
        )
    }
}

pub(super) fn plan(
    engine: &MagicEngine,
    action: &super::evaluator::CoreActionEffect,
    mutations: &mut Vec<MagicEventKind>,
) -> Result<(), EngineFault> {
    let super::evaluator::CoreActionEffect::RemoveAllCountersFromObject { target } = action else {
        return Err(EngineFault::InvalidResolutionEffect);
    };
    remove_all_counters(&mut Hooks {
        engine,
        target,
        mutations,
    })
}

//! Game-neutral contract for removing every counter kind from one object.
use std::collections::BTreeMap;
use vizier_engine::{
    ids::CounterKindId,
    remove_all_counters::{RemoveAllCountersHooks, remove_all_counters},
};

struct Hooks {
    available: bool,
    counters: BTreeMap<CounterKindId, i64>,
    removed: Vec<(CounterKindId, i64)>,
}

impl RemoveAllCountersHooks for Hooks {
    type Error = ();

    fn subject_available(&self) -> bool {
        self.available
    }

    fn counter_kinds(&self) -> Vec<CounterKindId> {
        self.counters
            .keys()
            .rev()
            .flat_map(|kind| [*kind, *kind])
            .collect()
    }

    fn counter_count(&self, kind: CounterKindId) -> i64 {
        self.counters.get(&kind).copied().unwrap_or(0)
    }

    fn remove(&mut self, kind: CounterKindId, amount: i64) -> Result<(), Self::Error> {
        self.removed.push((kind, amount));
        let remaining = self.counters.get(&kind).copied().unwrap_or(0) - amount;
        self.counters.insert(kind, remaining);
        Ok(())
    }
}

pub(crate) fn removes_each_counter_kind_once_in_stable_order() {
    let mut hooks = Hooks {
        available: true,
        counters: BTreeMap::from([
            (CounterKindId(8), 2),
            (CounterKindId(3), 4),
            (CounterKindId(5), 0),
        ]),
        removed: Vec::new(),
    };
    remove_all_counters(&mut hooks).unwrap();
    assert_eq!(
        hooks.removed,
        [(CounterKindId(3), 4), (CounterKindId(8), 2)]
    );
    assert_eq!(
        hooks.counters.values().copied().collect::<Vec<_>>(),
        [0, 0, 0]
    );
}

pub(crate) fn unavailable_subject_is_unchanged() {
    let mut hooks = Hooks {
        available: false,
        counters: BTreeMap::from([(CounterKindId(3), 4)]),
        removed: Vec::new(),
    };
    remove_all_counters(&mut hooks).unwrap();
    assert!(hooks.removed.is_empty());
    assert_eq!(hooks.counters[&CounterKindId(3)], 4);
}

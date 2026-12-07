//! Diagnostic cache work, excluded from ordinary engine builds.
//! Lookup probes include a missing epoch; hits are classified before copy-up.
//! These counters cover the five object-keyed tables, not variable ranges.

use super::recording::record;

#[derive(Default)]
pub(crate) enum Outcome {
    Direct,
    Inherited,
    Board,
    Object,
    #[default]
    Missing,
}

#[derive(Default)]
pub(crate) struct Lookup {
    probes: usize,
    pub(crate) outcome: Outcome,
}

impl Lookup {
    pub(crate) fn probe(&mut self) {
        self.probes += 1;
    }
}

impl Drop for Lookup {
    fn drop(&mut self) {
        record(|counts| {
            counts.memo_lookup_calls += 1;
            counts.memo_lookup_probes += self.probes;
            match self.outcome {
                Outcome::Direct => counts.memo_lookup_direct_hits += 1,
                Outcome::Inherited => counts.memo_lookup_inherited_hits += 1,
                Outcome::Board => counts.memo_lookup_board_misses += 1,
                Outcome::Object => counts.memo_lookup_object_misses += 1,
                Outcome::Missing => counts.memo_lookup_other_misses += 1,
            }
            if matches!(
                self.outcome,
                Outcome::Board | Outcome::Object | Outcome::Missing
            ) {
                counts.memo_lookup_miss_probes += self.probes;
            }
        });
    }
}

pub(crate) fn insert() {
    record(|counts| counts.memo_layer_insertions += 1);
}

pub(crate) fn inherit(parent_present: bool) {
    record(|counts| {
        counts.memo_inherit_attempts += 1;
        if parent_present {
            counts.memo_inherit_layers += 1;
        } else {
            counts.memo_inherit_missing_parent += 1;
        }
    });
}

pub(crate) fn flatten(ancestors: usize) {
    record(|counts| {
        counts.memo_flattenings += 1;
        counts.memo_flatten_ancestors += ancestors;
    });
}

pub(crate) fn keep(isolated: bool) {
    record(|counts| {
        if isolated {
            counts.memo_keep_isolated += 1;
        } else {
            counts.memo_keep_board += 1;
        }
    });
}

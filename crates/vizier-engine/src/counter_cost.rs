//! Exact counter-removal costs distributed among eligible objects.
use std::collections::{BTreeMap, BTreeSet};

#[path = "counter_cost_quantity.rs"]
mod quantity;
pub use quantity::plan_quantities;

/// Each choice spends one counter. The game checks the current incarnation,
/// eligibility and counter kind; repeated choices may spend distinct counters
/// on the same object. No payment is committed during validation.
pub trait CounterCostRules {
    type Choice;
    type Object: Copy + Ord;

    fn available(&self, choice: &Self::Choice) -> Option<(Self::Object, u64)>;
}

/// Group the selected counters and refuse unavailable counters or stale choices.
/// Unlike an effect, a cost must remove its full quantity and cannot saturate.
/// The result is ordered by object identity and contains no zero quantities.
#[must_use]
pub fn plan<R: CounterCostRules>(
    rules: &R,
    choices: &[R::Choice],
    minimum: u16,
    maximum: usize,
) -> Option<Vec<(R::Object, u64)>> {
    plan_quantities(
        rules,
        choices.iter().map(|choice| (choice, 1)),
        u64::from(minimum),
        u64::try_from(maximum).ok()?,
    )
}

/// Offer each eligible identity once when it still has an unselected counter.
/// An invalid payment prefix has no continuation. Candidate ordering is retained.
#[must_use]
pub fn candidates<R: CounterCostRules>(
    rules: &R,
    candidates: &[R::Choice],
    selected: &[R::Choice],
) -> Vec<R::Object> {
    let Some(paid) = plan(rules, selected, 0, usize::MAX) else {
        return Vec::new();
    };
    let paid = paid.into_iter().collect::<BTreeMap<_, _>>();
    let mut seen = BTreeSet::new();
    candidates
        .iter()
        .filter_map(|choice| {
            let (object, available) = rules.available(choice)?;
            (paid.get(&object).copied().unwrap_or(0) < available && seen.insert(object))
                .then_some(object)
        })
        .collect()
}

/// Bound the variable-choice domain by the counters on distinct eligible objects.
/// `limit` is the game's integer domain, not a limit on a permanent's counters.
#[must_use]
pub fn capacity<R: CounterCostRules>(rules: &R, choices: &[R::Choice], limit: i64) -> Option<i64> {
    if limit < 0 {
        return None;
    }
    let mut remaining = limit;
    let mut seen = BTreeSet::new();
    crate::query_aggregate::integer(
        choices,
        None,
        crate::query_aggregate::Reduction::Sum,
        |choice| {
            let Some((object, available)) = rules.available(choice) else {
                return Ok(None);
            };
            if !seen.insert(object) {
                return Ok(None);
            }
            let contribution =
                i64::try_from(available.min(remaining.unsigned_abs())).map_err(|_| ())?;
            remaining = remaining.checked_sub(contribution).ok_or(())?;
            Ok::<_, ()>(Some(contribution))
        },
    )
    .ok()
}

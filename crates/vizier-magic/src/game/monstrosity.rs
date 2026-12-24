//! CR 701.37: monstrosity belongs to an incarnation, not to its counters.
use super::{EngineFault, query::RulesQuery};
use crate::state::{MONSTROUS_DESIGNATION, MagicEventKind, RuleTag, TargetRef};

pub(super) fn plan(
    query: RulesQuery<'_>,
    target: &TargetRef,
    amount: i64,
    mutations: &mut Vec<MagicEventKind>,
) -> Result<(), EngineFault> {
    super::counter_designation::plan(
        query,
        target,
        amount,
        (MONSTROUS_DESIGNATION, RuleTag(70137)),
        mutations,
    )
}

/// Monstrosity is a designation, independent of how many +1/+1 counters
/// a permanent holds. Only its first acquisition in this incarnation fires.
pub(super) fn acquired(
    before: &[crate::state::DesignationState],
    after: &[crate::state::DesignationState],
) -> bool {
    use crate::state::{Duration, RulesSource, TypedValue};
    !before
        .iter()
        .any(|entry| entry.kind == MONSTROUS_DESIGNATION)
        && after.iter().any(|entry| {
            entry.kind == MONSTROUS_DESIGNATION
                && entry.slot == 0
                && matches!(entry.value, TypedValue::Bool(true))
                && matches!(entry.source, RulesSource::Rule(RuleTag(70137)))
                && matches!(entry.duration, Duration::Permanent)
        })
}

#[cfg(test)]
#[path = "monstrosity_tests.rs"]
pub(in crate::game) mod tests;

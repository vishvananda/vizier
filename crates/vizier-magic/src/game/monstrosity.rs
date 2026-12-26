//! CR 701.37: monstrosity belongs to an incarnation, not to its counters.
use super::{EngineFault, query::RulesQuery};
use crate::state::{
    Duration, MONSTROUS_DESIGNATION, MagicEventKind, RuleTag, RulesSource, TargetRef, TypedValue,
};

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
        // The designation keeps X for "when this becomes monstrous"
        // (rule 701.37c).
        (
            MONSTROUS_DESIGNATION,
            RuleTag(70137),
            TypedValue::Integer(amount.into()),
        ),
        mutations,
    )
}

/// Monstrosity is a designation, independent of how many +1/+1 counters
/// a permanent holds. Only its first acquisition in this incarnation fires.
pub(super) fn acquired(
    before: &[crate::state::DesignationState],
    after: &[crate::state::DesignationState],
) -> Option<crate::state::GameInt> {
    if before
        .iter()
        .any(|entry| entry.kind == MONSTROUS_DESIGNATION)
    {
        return None;
    }
    after.iter().find_map(|entry| {
        if let TypedValue::Integer(amount) = entry.value
            && entry.kind == MONSTROUS_DESIGNATION
            && entry.slot == 0
            && matches!(entry.source, RulesSource::Rule(RuleTag(70137)))
            && matches!(entry.duration, Duration::Permanent)
        {
            Some(amount)
        } else {
            None
        }
    })
}

/// Keep the X of the monstrosity for the abilities that trigger on it, as the
/// amount of the event.
pub(super) fn store_x(x: crate::state::GameInt, observed: &mut [super::triggers::ObservedTrigger]) {
    for trigger in observed {
        trigger.captured.push(TypedValue::Integer(x));
    }
}

#[cfg(test)]
#[path = "monstrosity_tests.rs"]
pub(in crate::game) mod tests;

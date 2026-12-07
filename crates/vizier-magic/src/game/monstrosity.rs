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

#[cfg(test)]
#[path = "monstrosity_tests.rs"]
pub(in crate::game) mod tests;

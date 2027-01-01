//! CR 719.3: solved is a noncopiable designation of one permanent incarnation.
use super::{EngineFault, permanent_designation, query::RulesQuery};
use crate::state::{MagicEventKind, RuleTag, TargetRef};

pub(super) const RULE: RuleTag = RuleTag(719);

pub(super) fn plan(
    query: RulesQuery<'_>,
    target: &TargetRef,
    mutations: &mut Vec<MagicEventKind>,
) -> Result<(), EngineFault> {
    permanent_designation::plan(
        permanent_designation::Mark::Solved,
        query,
        target,
        mutations,
    )
}

#[cfg(test)]
#[path = "case_tests.rs"]
pub(crate) mod tests;

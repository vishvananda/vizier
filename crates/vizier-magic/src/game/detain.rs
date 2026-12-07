//! Detain (CR 701.35) restricts the captured permanent, independently of its controller.
use super::query::RulesQuery;
use crate::state::RuleTag;
use vizier_core::ObjectId;

pub(super) const DETAIN: RuleTag = RuleTag(70135);

pub(super) fn is_detained<'a>(engine: impl Into<RulesQuery<'a>>, object: ObjectId) -> bool {
    super::rule_query_effect::restricts_object(engine, DETAIN, object)
}

#[cfg(test)]
#[path = "detain_tests.rs"]
pub(in crate::game) mod tests;

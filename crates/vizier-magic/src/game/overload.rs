//! Overload provenance and focused casting-form regression tests.
use crate::state::RuleTag;
pub(super) const OVERLOAD_CAST: RuleTag = RuleTag(70296);

#[cfg(test)]
#[path = "overload_tests.rs"]
pub(crate) mod tests;

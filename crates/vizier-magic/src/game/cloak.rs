//! Cloak is manifest's mana-cost special action with disguise's copiable ward.
use crate::state::RuleTag;

pub(super) const CLOAK_FACE_DOWN: RuleTag = RuleTag(62);

#[cfg(test)]
#[path = "cloak_tests.rs"]
pub(crate) mod tests;

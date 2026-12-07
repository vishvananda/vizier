//! Decode Storied's persistent player guard from its typed condition.
use super::{RulesTextErrorKind, RulesTextToken};
use crate::{PermanentSetCondition, PermanentSetPredicate, PermanentSetQuantifier};

pub(super) fn condition(
    condition: &PermanentSetCondition,
) -> Option<Result<Vec<RulesTextToken>, RulesTextErrorKind>> {
    if condition.quantifier != PermanentSetQuantifier::SourceControllerHasEnduringStory {
        return None;
    }
    if condition.predicate != PermanentSetPredicate::default() {
        return Some(Err(RulesTextErrorKind::InvalidProgramShape(
            "enduring story condition",
        )));
    }
    Some(Ok(vec![RulesTextToken::Text(
        if condition.negated {
            "you don't have an enduring story"
        } else {
            "you have an enduring story"
        }
        .to_owned(),
    )]))
}

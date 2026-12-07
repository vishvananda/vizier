//! Player-owned static guards without a battlefield set.
use super::{RulesTextErrorKind, RulesTextToken};
use crate::{PermanentSetCondition, PermanentSetPredicate, PermanentSetQuantifier};
fn invalid() -> RulesTextErrorKind {
    RulesTextErrorKind::InvalidProgramShape("player condition")
}
pub(super) fn render(
    condition: &PermanentSetCondition,
) -> Option<Result<Vec<RulesTextToken>, RulesTextErrorKind>> {
    if let Some(rendered) = super::celebration_render::static_condition(condition) {
        return Some(rendered);
    }
    let predicate = &condition.predicate;
    if let PermanentSetQuantifier::SourceControllerLifeAtMost(threshold) = condition.quantifier {
        return Some(if predicate == &PermanentSetPredicate::default() {
            Ok(vec![RulesTextToken::Text(if condition.negated {
                format!("you have more than {threshold} life")
            } else {
                format!("you have {threshold} or less life")
            })])
        } else {
            Err(invalid())
        });
    }
    if condition.quantifier == PermanentSetQuantifier::SourceControllerHandEmpty {
        if predicate != &PermanentSetPredicate::default() {
            return Some(Err(invalid()));
        }
        return Some(Ok(vec![RulesTextToken::Text(
            if condition.negated {
                "you have cards in hand"
            } else {
                "you have no cards in hand"
            }
            .to_owned(),
        )]));
    }
    None
}

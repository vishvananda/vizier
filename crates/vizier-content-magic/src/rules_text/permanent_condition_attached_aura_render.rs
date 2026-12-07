use crate::{PermanentSetCondition, PermanentSetPredicate, PermanentSetQuantifier};

use super::super::{RulesTextErrorKind, RulesTextToken};

pub(super) fn render(
    condition: &PermanentSetCondition,
) -> Option<Result<Vec<RulesTextToken>, RulesTextErrorKind>> {
    (condition.quantifier == PermanentSetQuantifier::AttachedObjectHasOtherAura).then(|| {
        if condition.negated || condition.predicate != PermanentSetPredicate::default() {
            return Err(super::invalid());
        }
        Ok(vec![RulesTextToken::Text(
            "another Aura is attached to enchanted creature".to_owned(),
        )])
    })
}

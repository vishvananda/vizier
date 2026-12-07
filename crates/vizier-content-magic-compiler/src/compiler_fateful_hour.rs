//! Fateful hour is an ability word. The printed life guard has the rules meaning.
use crate::EffectCondition;

pub(crate) fn lower_condition(
    condition: &EffectCondition,
    negated: bool,
) -> Option<crate::PermanentSetCondition> {
    let EffectCondition::SourceControllerLifeAtMost(threshold) = condition else {
        return None;
    };
    Some(crate::PermanentSetCondition {
        negated,
        predicate: crate::PermanentSetPredicate::default(),
        quantifier: crate::PermanentSetQuantifier::SourceControllerLifeAtMost(*threshold),
    })
}

#[path = "compiler_fateful_hour_program.rs"]
mod program;
pub(crate) use program::lower;

#[cfg(test)]
#[path = "compiler_fateful_hour_tests.rs"]
pub(crate) mod tests;

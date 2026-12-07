//! Validate a distinct-object cost whose current contributions meet a threshold.
use std::collections::BTreeSet;

/// The game resolves each choice and checks eligibility before contributing its
/// current signed value. Negative contributions are retained, never clamped.
pub trait ThresholdRules {
    type Choice;
    type Object: Ord;

    fn contribution(&self, choice: &Self::Choice) -> Option<(Self::Object, i64)>;
}

/// Sum eligible, distinct selections without performing any payment. Refuse a
/// stale or ineligible choice, a repeated identity, or arithmetic overflow.
/// Games prepare and commit their payment only after this validation succeeds.
#[must_use]
pub fn selected_total<R: ThresholdRules>(rules: &R, choices: &[R::Choice]) -> Option<i64> {
    let mut seen = BTreeSet::new();
    let mut total = 0_i64;
    for choice in choices {
        let (object, contribution) = rules.contribution(choice)?;
        if !seen.insert(object) {
            return None;
        }
        total = total.checked_add(contribution)?;
    }
    Some(total)
}

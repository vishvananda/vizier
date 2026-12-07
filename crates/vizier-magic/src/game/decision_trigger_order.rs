//! Bounded full permutations for production trigger-order decisions.
use super::{
    BoundedDecisionChoices, DecisionEnumerationError, PendingTriggerOrderDecision,
    VisibleTriggerOrderDecision, decision_indices,
};
use crate::state::TriggerId;
use std::collections::BTreeSet;

impl PendingTriggerOrderDecision {
    /// Enumerate bottom-to-top orders of distinct trigger occurrences. Bind each
    /// result with `choose`; these IDs belong only to this engine/request.
    ///
    /// # Errors
    /// Rejects malformed requests and structural limits before expansion.
    pub fn bounded_orders(
        &self,
        limit: usize,
    ) -> Result<BoundedDecisionChoices<Vec<TriggerId>>, DecisionEnumerationError> {
        orders(self.candidates.iter().copied(), TriggerId(0), limit)
    }
}

impl VisibleTriggerOrderDecision {
    /// Enumerate orders using this recipient request's option IDs. Identical
    /// source/ability presentations remain distinct occurrences. These option
    /// IDs are not persistent or cross-world semantic occurrence bindings.
    ///
    /// # Errors
    /// Rejects malformed requests and structural limits before expansion.
    pub fn bounded_orders(
        &self,
        limit: usize,
    ) -> Result<BoundedDecisionChoices<Vec<u32>>, DecisionEnumerationError> {
        orders(
            self.candidates.iter().map(|candidate| candidate.id),
            0,
            limit,
        )
    }
}

fn orders<T: Copy + Ord>(
    candidates: impl ExactSizeIterator<Item = T>,
    invalid: T,
    limit: usize,
) -> Result<BoundedDecisionChoices<Vec<T>>, DecisionEnumerationError> {
    let count = candidates.len();
    if limit > super::MAX_ENUMERATED_DECISION_CHOICES
        || count > super::MAX_ENUMERATED_OBJECT_POSITIONS
    {
        return Err(DecisionEnumerationError::Limit);
    }
    if count < 2 {
        return Err(DecisionEnumerationError::InvalidRequest);
    }
    let candidates = candidates.collect::<Vec<_>>();
    if candidates.contains(&invalid) || candidates.iter().collect::<BTreeSet<_>>().len() != count {
        return Err(DecisionEnumerationError::InvalidRequest);
    }
    let mut indices = decision_indices::prefix(
        decision_indices::Shape {
            count,
            minimum: count,
            maximum: count,
            ordered: true,
            repeated: false,
        },
        limit + 1,
    );
    let complete = indices.len() <= limit;
    indices.truncate(limit);
    Ok(BoundedDecisionChoices {
        choices: indices
            .into_iter()
            .map(|indices| indices.into_iter().map(|index| candidates[index]).collect())
            .collect(),
        complete,
    })
}

#[cfg(test)]
#[path = "decision_trigger_order_tests.rs"]
mod tests;

//! Bounded non-target object selections from production request schemas.
use super::{
    BoundedDecisionChoices, DecisionEnumerationError, MAX_ENUMERATED_DECISION_CHOICES,
    PendingObjectGroupDecision, VisibleObjectGroupDecision, decision_indices,
};
use std::collections::BTreeSet;
use vizier_core::ObjectId;

pub use vizier_magic_state::MAX_ENUMERATED_OBJECT_CANDIDATES;
pub const MAX_ENUMERATED_OBJECT_POSITIONS: usize = 64;

impl PendingObjectGroupDecision {
    /// Enumerates unique object selections, preserving request ordering semantics.
    ///
    /// # Errors
    /// Rejects malformed ranges, duplicate candidates and structural excess.
    pub fn bounded_selections(
        &self,
        limit: usize,
    ) -> Result<BoundedDecisionChoices<Vec<ObjectId>>, DecisionEnumerationError> {
        selections(
            &self.candidates,
            self.minimum,
            self.maximum,
            self.ordered,
            limit,
        )
    }
}

impl VisibleObjectGroupDecision {
    /// Enumerates the same domain using recipient-local object handles.
    /// Cancellation is separate; completeness covers this selection domain only.
    ///
    /// # Errors
    /// Rejects malformed ranges, duplicate candidates and structural excess.
    pub fn bounded_selections(
        &self,
        limit: usize,
    ) -> Result<BoundedDecisionChoices<Vec<u64>>, DecisionEnumerationError> {
        if self.kind == super::ObjectGroupChoiceKind::SacrificePermanents
            && self.cancelable
            && self.minimum == 0
            && self.maximum > 0
        {
            if limit > MAX_ENUMERATED_DECISION_CHOICES {
                return Err(DecisionEnumerationError::Limit);
            }
            let mut exact = selections(
                &self.candidates,
                self.maximum,
                self.maximum,
                self.ordered,
                limit.saturating_sub(1),
            )?;
            if limit == 0 {
                exact.complete = false;
            } else {
                exact.choices.insert(0, Vec::new());
            }
            return Ok(exact);
        }
        selections(
            &self.candidates,
            self.minimum,
            self.maximum,
            self.ordered,
            limit,
        )
    }
}

impl crate::PendingObjectChoiceDecision {
    /// Enumerates the engine's single-object candidates without an invented default.
    ///
    /// # Errors
    /// Rejects duplicate candidates and structural excess.
    pub fn bounded_selections(
        &self,
        limit: usize,
    ) -> Result<BoundedDecisionChoices<ObjectId>, DecisionEnumerationError> {
        let domain = selections(&self.candidates, 1, 1, false, limit)?;
        Ok(BoundedDecisionChoices {
            choices: domain
                .choices
                .into_iter()
                .map(|selection| selection[0])
                .collect(),
            complete: domain.complete,
        })
    }
}

impl crate::VisibleObjectChoiceDecision {
    /// Enumerates recipient-local single-object candidates. Cancellation is separate.
    ///
    /// # Errors
    /// Rejects duplicate candidates and structural excess.
    pub fn bounded_selections(
        &self,
        limit: usize,
    ) -> Result<BoundedDecisionChoices<u64>, DecisionEnumerationError> {
        let domain = selections(&self.candidates, 1, 1, false, limit)?;
        Ok(BoundedDecisionChoices {
            choices: domain
                .choices
                .into_iter()
                .map(|selection| selection[0])
                .collect(),
            complete: domain.complete,
        })
    }
}

fn selections<T: Copy + Ord>(
    candidates: &[T],
    minimum: u32,
    maximum: u32,
    ordered: bool,
    limit: usize,
) -> Result<BoundedDecisionChoices<Vec<T>>, DecisionEnumerationError> {
    if limit > MAX_ENUMERATED_DECISION_CHOICES
        || candidates.len() > MAX_ENUMERATED_OBJECT_CANDIDATES
    {
        return Err(DecisionEnumerationError::Limit);
    }
    if minimum > maximum || candidates.iter().collect::<BTreeSet<_>>().len() != candidates.len() {
        return Err(DecisionEnumerationError::InvalidRequest);
    }
    let maximum = (maximum as usize).min(candidates.len());
    if maximum > MAX_ENUMERATED_OBJECT_POSITIONS {
        return Err(DecisionEnumerationError::Limit);
    }
    let mut indices = decision_indices::prefix(
        decision_indices::Shape {
            count: candidates.len(),
            minimum: minimum as usize,
            maximum,
            ordered,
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
#[path = "decision_objects_tests.rs"]
mod tests;

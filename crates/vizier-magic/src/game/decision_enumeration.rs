//! Bounded enumeration of production numeric choice requests. Values and bounds
//! come from the engine; this module has no card, cost or evaluation policy.

use std::collections::BTreeSet;

use super::{PendingVariable, PendingVariableDecision, VariableSelection, VisibleVariableDecision};
use crate::state::GameInt;

pub const MAX_ENUMERATED_DECISION_CHOICES: usize = 1024;
pub const MAX_ENUMERATED_DECISION_VARIABLES: usize = 64;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct BoundedDecisionChoices<T> {
    pub choices: Vec<T>,
    /// Exhausted this request's assignment domain. Cancellation, other decision
    /// kinds and action offers are separate; this alone never proves forced play.
    pub complete: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DecisionEnumerationError {
    Limit,
    InvalidRequest,
    UnsupportedDecision,
}

impl PendingVariableDecision {
    /// Enumerates whole assignments, retaining every named variable. Decision
    /// identity remains local; callers bind selections to this request's fence.
    ///
    /// # Errors
    /// Rejects invalid ranges, duplicate variables or exceeded structural bounds.
    pub fn bounded_assignments(
        &self,
        limit: usize,
    ) -> Result<BoundedDecisionChoices<Vec<VariableSelection>>, DecisionEnumerationError> {
        variable_assignments(&self.variables, limit)
    }
}

impl VisibleVariableDecision {
    /// Enumerates the same domain as the production pending request without
    /// requiring access to a private command cursor or engine state.
    ///
    /// # Errors
    /// Rejects invalid ranges, duplicate variables or exceeded structural bounds.
    pub fn bounded_assignments(
        &self,
        limit: usize,
    ) -> Result<BoundedDecisionChoices<Vec<VariableSelection>>, DecisionEnumerationError> {
        variable_assignments(&self.variables, limit)
    }
}

fn variable_assignments(
    variables: &[PendingVariable],
    limit: usize,
) -> Result<BoundedDecisionChoices<Vec<VariableSelection>>, DecisionEnumerationError> {
    if limit > MAX_ENUMERATED_DECISION_CHOICES
        || variables.len() > MAX_ENUMERATED_DECISION_VARIABLES
    {
        return Err(DecisionEnumerationError::Limit);
    }
    let mut ids = BTreeSet::new();
    if variables.is_empty()
        || variables
            .iter()
            .any(|variable| !variable.valid_domain() || !ids.insert(variable.id))
    {
        return Err(DecisionEnumerationError::InvalidRequest);
    }
    let mut values: Vec<_> = variables.iter().map(|variable| variable.minimum).collect();
    let mut choices = Vec::new();
    loop {
        if choices.len() == limit {
            return Ok(BoundedDecisionChoices {
                choices,
                complete: false,
            });
        }
        choices.push(
            variables
                .iter()
                .zip(&values)
                .map(|(variable, value)| VariableSelection {
                    variable: variable.id,
                    value: *value,
                })
                .collect(),
        );
        if !advance(variables, &mut values) {
            return Ok(BoundedDecisionChoices {
                choices,
                complete: true,
            });
        }
    }
}

// An iterative mixed-radix counter avoids recursive stack growth and computing
// a potentially overflowing Cartesian product/range width. At most limit+1
// assignments are examined, including the witness that marks a truncated prefix.
fn advance(variables: &[PendingVariable], values: &mut [GameInt]) -> bool {
    for index in (0..variables.len()).rev() {
        let range = &variables[index];
        let value = values[index];
        let successor = if range.allowed_values.is_empty() {
            // Strictly below an i64 maximum, so increment cannot overflow.
            (value < range.maximum).then(|| GameInt::new(value.get() + 1))
        } else {
            range
                .allowed_values
                .binary_search(&value)
                .ok()
                .and_then(|position| range.allowed_values.get(position + 1).copied())
        };
        if let Some(next) = successor {
            values[index] = next;
            return true;
        }
        values[index] = variables[index].minimum;
    }
    false
}

#[cfg(test)]
#[path = "decision_enumeration_tests.rs"]
mod tests;

#[cfg(test)]
#[path = "decision_enumeration_engine_tests.rs"]
mod engine_tests;

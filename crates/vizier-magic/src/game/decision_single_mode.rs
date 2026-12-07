//! Bounded enumeration for vocabulary choices, whose domain is linear.
use super::{BoundedDecisionChoices, DecisionEnumerationError, MAX_ENUMERATED_DECISION_CHOICES};
use crate::state::ModeId;
use std::collections::BTreeSet;

pub(super) fn selections(
    modes: &[ModeId],
    limit: usize,
) -> Result<BoundedDecisionChoices<Vec<ModeId>>, DecisionEnumerationError> {
    if modes.len() > MAX_ENUMERATED_DECISION_CHOICES || limit > MAX_ENUMERATED_DECISION_CHOICES {
        return Err(DecisionEnumerationError::Limit);
    }
    if modes.iter().collect::<BTreeSet<_>>().len() != modes.len() {
        return Err(DecisionEnumerationError::InvalidRequest);
    }
    Ok(BoundedDecisionChoices {
        choices: modes.iter().take(limit).map(|mode| vec![*mode]).collect(),
        complete: limit >= modes.len(),
    })
}

#[cfg(test)]
pub(super) mod tests {
    use super::*;
    pub(in crate::game::decision_modes) fn vocabulary_choices_exhaust_or_report_an_exact_prefix() {
        let modes = (1..=300).map(ModeId).collect::<Vec<_>>();
        let all = selections(&modes, 300).unwrap();
        assert!(all.complete);
        assert_eq!(all.choices.len(), 300);
        assert_eq!(all.choices[299], vec![ModeId(300)]);
        let prefix = selections(&modes, 17).unwrap();
        assert!(!prefix.complete);
        assert_eq!(prefix.choices, all.choices[..17]);
        assert_eq!(
            selections(&[ModeId(1), ModeId(1)], 2),
            Err(DecisionEnumerationError::InvalidRequest)
        );
    }
}

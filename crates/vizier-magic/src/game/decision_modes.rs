//! Mode selection uses the production request's cardinality and distinct IDs.
use super::{
    BoundedDecisionChoices, DecisionEnumerationError, MAX_ENUMERATED_DECISION_CHOICES,
    PendingModeDecision, VisibleModeDecision,
};
use crate::state::ModeId;
use vizier_engine::mode_selection::WeightBudget;

pub(super) fn printed_order(modes: &[ModeId]) -> Vec<ModeId> {
    let mut modes = modes.to_vec();
    modes.sort_unstable();
    modes
}

pub const MAX_ENUMERATED_DECISION_MODES: usize = 64;
#[path = "decision_single_mode.rs"]
mod single;

pub(in crate::game) fn valid_choice(
    mode_choice: Option<&vizier_content_magic::ModeChoiceDefinition>,
    modes: &[ModeId],
) -> bool {
    match mode_choice {
        None => modes.is_empty(),
        Some(choice) => {
            let count = u16::try_from(modes.len()).unwrap_or(u16::MAX);
            let printed: Vec<_> = choice
                .modes
                .iter()
                .map(|mode| ModeId(mode.ordinal))
                .collect();
            vizier_engine::mode_selection::SelectionPolicy {
                minimum: u32::from(choice.minimum),
                maximum: u32::from(choice.maximum),
                allow_repetition: choice.allow_repetition,
            }
            .accepts(&printed, modes)
                && budget(choice, &printed).is_none_or(|budget| budget.accepts(&printed, modes))
                && (choice.entwine.is_none()
                    || count == choice.minimum
                    || modes.len() == choice.modes.len())
        }
    }
}

/// The budget of a weighted choice over `offered` (rule 700.2i): the maximum
/// is the total.
pub(in crate::game) fn budget(
    choice: &vizier_content_magic::ModeChoiceDefinition,
    offered: &[ModeId],
) -> Option<WeightBudget> {
    if choice.weights.is_empty() {
        return None;
    }
    let weights = offered
        .iter()
        .map(|offered| {
            choice
                .modes
                .iter()
                .zip(&choice.weights)
                .find(|(mode, _)| mode.ordinal == offered.0)
                .map_or(u32::MAX, |(_, weight)| u32::from(*weight))
        })
        .collect();
    Some(WeightBudget {
        total: u32::from(choice.maximum),
        weights,
    })
}

impl PendingModeDecision {
    /// Enumerates distinct mode subsets in the request's order. Cancellation is
    /// separate; a complete subset domain does not establish a forced action.
    ///
    /// # Errors
    /// Rejects duplicate mode IDs, inverted bounds and structural limits.
    pub fn bounded_selections(
        &self,
        limit: usize,
    ) -> Result<BoundedDecisionChoices<Vec<ModeId>>, DecisionEnumerationError> {
        selections(
            &self.modes,
            self.minimum,
            self.maximum,
            self.allow_repetition,
            self.budget.as_ref(),
            limit,
        )
    }
}

impl VisibleModeDecision {
    /// Enumerates the mode subsets of the production pending request, without
    /// those that name a mode the player cannot choose.
    ///
    /// # Errors
    /// Rejects duplicate mode IDs, inverted bounds and structural limits.
    pub fn bounded_selections(
        &self,
        limit: usize,
    ) -> Result<BoundedDecisionChoices<Vec<ModeId>>, DecisionEnumerationError> {
        selections(
            &self.modes,
            self.minimum,
            self.maximum,
            self.allow_repetition,
            self.budget.as_ref(),
            limit,
        )
    }
}

#[cfg(test)]
fn mode_selections(
    modes: &[ModeId],
    minimum: u32,
    maximum: u32,
    limit: usize,
) -> Result<BoundedDecisionChoices<Vec<ModeId>>, DecisionEnumerationError> {
    selections(modes, minimum, maximum, false, None, limit)
}

fn selections(
    modes: &[ModeId],
    minimum: u32,
    maximum: u32,
    allow_repetition: bool,
    budget: Option<&WeightBudget>,
    limit: usize,
) -> Result<BoundedDecisionChoices<Vec<ModeId>>, DecisionEnumerationError> {
    if minimum == 1 && maximum == 1 && !allow_repetition && budget.is_none() {
        return single::selections(modes, limit);
    }
    if modes.len() > MAX_ENUMERATED_DECISION_MODES || limit > MAX_ENUMERATED_DECISION_CHOICES {
        return Err(DecisionEnumerationError::Limit);
    }
    // Enumeration cannot allocate an answer larger than the public domain bound.
    if allow_repetition && maximum as usize > MAX_ENUMERATED_DECISION_MODES {
        return Err(DecisionEnumerationError::Limit);
    }
    let (choices, complete) = vizier_engine::mode_selection::SelectionPolicy {
        minimum,
        maximum,
        allow_repetition,
    }
    .enumerate_within(modes, budget, limit)
    .map_err(|_| DecisionEnumerationError::InvalidRequest)?;
    Ok(BoundedDecisionChoices { choices, complete })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn mode_domain_preserves_printed_order_and_exhausts_all_cardinalities() {
        single::tests::vocabulary_choices_exhaust_or_report_an_exact_prefix();
        let modes = [ModeId(7), ModeId(3), ModeId(9)];
        let all = mode_selections(&modes, 0, 2, 7).unwrap();
        assert!(all.complete);
        assert_eq!(
            all.choices,
            vec![
                vec![],
                vec![modes[0]],
                vec![modes[1]],
                vec![modes[2]],
                vec![modes[0], modes[1]],
                vec![modes[0], modes[2]],
                vec![modes[1], modes[2]]
            ]
        );
        for limit in 0..7 {
            let prefix = mode_selections(&modes, 0, 2, limit).unwrap();
            assert!(!prefix.complete);
            assert_eq!(prefix.choices, all.choices[..limit]);
        }
    }

    #[test]
    fn a_mode_budget_bounds_the_offered_domain() {
        let modes = [ModeId(1), ModeId(2), ModeId(3)];
        let budget = WeightBudget {
            total: 3,
            weights: vec![1, 2, 3],
        };
        let all = selections(&modes, 0, 3, true, Some(&budget), 16).unwrap();
        // None, each mode alone, 1 1, 1 2 and 1 1 1.
        assert!(all.complete);
        assert_eq!(all.choices.len(), 7);
        assert!(budget.accepts(&modes, &[ModeId(2), ModeId(1)]));
        assert!(!budget.accepts(&modes, &[ModeId(2), ModeId(2)]));
    }

    #[test]
    fn optional_mode_empty_answer_is_distinct_from_cancellation() {
        use crate::MagicCommand;
        use vizier_core::{DecisionId, ObjectId, PlayerId, StateRevision};
        let mut decision = PendingModeDecision {
            allow_repetition: false,
            budget: None,
            id: DecisionId(7),
            player: PlayerId(1),
            authority: PlayerId(1),
            spell: ObjectId::from_parts(3, 1),
            expected_revision: StateRevision(9),
            minimum: 0,
            maximum: 1,
            modes: vec![ModeId(1), ModeId(2)],
        };
        assert!(
            matches!(decision.choose_none(), Some(MagicCommand::ChooseModes { modes, .. }) if modes.is_empty())
        );
        assert!(matches!(
            decision.cancel(),
            MagicCommand::DecisionCancellation { .. }
        ));
        assert!(decision.choose_one(ModeId(1)).is_some());
        assert!(decision.choose_one(ModeId(2)).is_some());
        assert!(decision.choose_one(ModeId(3)).is_none());
        assert!(decision.choose_modes(vec![ModeId(1), ModeId(2)]).is_none());
        let domain = decision.bounded_selections(3).unwrap();
        assert!(domain.complete);
        assert_eq!(
            domain.choices,
            vec![vec![], vec![ModeId(1)], vec![ModeId(2)]]
        );
        decision.minimum = 1;
        assert!(decision.choose_none().is_none());
    }

    #[test]
    fn mode_domain_handles_empty_and_impossible_domains_without_false_truncation() {
        let empty = mode_selections(&[], 0, 0, 1).unwrap();
        assert!(empty.complete);
        assert_eq!(empty.choices, vec![vec![]]);
        let impossible = mode_selections(&[ModeId(0)], 2, 3, 0).unwrap();
        assert!(impossible.complete && impossible.choices.is_empty());
        assert_eq!(
            mode_selections(&[ModeId(0), ModeId(0)], 0, 1, 1),
            Err(DecisionEnumerationError::InvalidRequest)
        );
        assert_eq!(
            mode_selections(&[], 2, 1, 1),
            Err(DecisionEnumerationError::InvalidRequest)
        );
        assert_eq!(
            mode_selections(&[], 0, 0, 1025),
            Err(DecisionEnumerationError::Limit)
        );
        let many: Vec<_> = (0..65).map(ModeId).collect();
        assert_eq!(
            mode_selections(&many, 1, 2, 1),
            Err(DecisionEnumerationError::Limit)
        );
    }
}

#[cfg(test)]
#[path = "decision_modes_engine_tests.rs"]
mod engine_tests;

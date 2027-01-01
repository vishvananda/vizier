//! The payable values of X when a reduction starts at a value of X, as one
//! that reads "spells with mana value 4 or greater cost {3} less". There the
//! mana to pay can fall while X grows, so the payable values have gaps and are
//! listed (rule 601.2f).
//!
//! Work: a subject that no reduction lowers reads two prices. Else one price
//! for each value up to the mana at hand plus the reduction, at most 200, and
//! one payment test for each only when the price falls somewhere.
#![forbid(clippy::wildcard_enum_match_arm)]

use std::ops::RangeInclusive;

use vizier_core::CheckedI64;

use super::{PendingVariable, choices_for_x, required_mana};
use crate::game::MagicEngine;
use crate::game::in_flight::InFlightSubject;
use crate::state::VariableId;

const BEYOND_REDUCTIONS: i64 = 1 << 30;
const MOST_LISTED: i64 = 200;

impl MagicEngine {
    /// The least mana that the total cost asks for at this X.
    pub(super) fn mana_demand_at(&self, subject: InFlightSubject, value: i64) -> Option<i64> {
        let mut choices = choices_for_x(value);
        choices.offered = crate::game::flashback::variable_election(self, subject);
        self.requirements_options_with_static_modifiers(subject, &choices)?
            .iter()
            .map(|(requirements, _)| {
                requirements.iter().fold(0_i64, |total, requirement| {
                    total.saturating_add(required_mana(requirement))
                })
            })
            .min()
    }

    /// The values of X to test one by one, where the price falls somewhere as
    /// X grows. `maximum` is the mana at hand for X.
    pub(super) fn values_across_reductions(
        &self,
        subject: InFlightSubject,
        (minimum, maximum, limit): (i64, i64, i64),
    ) -> Option<RangeInclusive<i64>> {
        let none = self.mana_demand_at(subject, 0)?;
        let large = self.mana_demand_at(subject, BEYOND_REDUCTIONS)?;
        let unused = BEYOND_REDUCTIONS.saturating_sub(large.saturating_sub(none));
        if unused <= 0 {
            return None;
        }
        let upper = maximum
            .max(0)
            .saturating_add(unused)
            .min(limit)
            .min(MOST_LISTED);
        let mut before = self.mana_demand_at(subject, minimum)?;
        let falls = (minimum.saturating_add(1)..=upper).any(|value| {
            let price = self.mana_demand_at(subject, value);
            let fell = price.is_some_and(|price| price < before);
            before = price.unwrap_or(before);
            fell
        });
        falls.then_some(minimum..=upper)
    }
}

/// The question for X with the payable ones of `values`.
pub(super) fn listed(
    values: RangeInclusive<i64>,
    payable: &dyn Fn(i64) -> bool,
) -> Option<PendingVariable> {
    PendingVariable::from_sorted_values(
        VariableId(0),
        values
            .filter(|value| payable(*value))
            .map(CheckedI64::new)
            .collect(),
    )
}

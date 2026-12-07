//! The hand-written theory plus a learned correction to it.
//!
//! Four offline measurements and two arenas said the same thing about
//! fitting a leaf value from scratch: a sparse model over the token schema
//! can be better calibrated than [`super::MaterialEvaluator`], separate
//! sibling decisions more sharply than it does, and agree with a deep search
//! about which candidate is best more often than it does, and still lose to
//! it two games to one. A depth-one arena, where a minimax search is nothing
//! but its evaluator, loses by the same margin, so the deficit is in the
//! ordering itself and not in anything the search does with it. The
//! [plan](../../../../design/bot-learned-search.md) calls what is missing a
//! **graceful floor**.
//!
//! This is that floor. The value is the theory's score plus a learned term,
//! and the learned term starts at zero, so an unfitted residual plays exactly
//! as the theory plays and a fit can only be asked for what the theory is
//! missing. It is the same question every other arena asked, minus the part
//! nobody needs answered: whether 28,000 rows can rediscover a decade of
//! domain knowledge.
//!
//! The two halves have to be summed in units they share, and they do not
//! start out sharing any. A correction is fitted as a logit, and the theory's
//! score becomes a logit only through the link the corpus fitted, so a
//! residual carries `units_per_logit`: how many of the theory's score units
//! one logit of correction is worth. Getting this wrong is not a subtle
//! mis-scaling. At the linear model's own scale one correction logit is
//! [`SCORE_PER_LOGIT`] units against the theory's few hundred, which measured
//! as a correction outweighing its base twenty-nine to one -- a replacement
//! with the theory added as a rounding error.
//!
//! Both halves are integer, so the sum keeps the native and WASM byte parity
//! the search is required to have.

use vizier_core::PlayerId;

use super::{
    LinearEvaluator, LinearModel, MaterialEvaluator, SCORE_PER_LOGIT, SearchEvaluator, SearchScore,
};
use crate::{CardPack, SimulationEvaluationObservation};

/// The theory's score plus a learned correction.
pub struct ResidualEvaluator {
    base: MaterialEvaluator,
    correction: LinearEvaluator,
    units_per_logit: i64,
}

impl ResidualEvaluator {
    /// A correction over the theory at whichever weights each was given.
    ///
    /// `units_per_logit` is the theory's score units one logit of correction
    /// is worth, which is `SCORE_UNIT / scale` for the logistic link the
    /// correction was fitted under. It is a property of the fit and not of
    /// either model, so it is supplied rather than assumed.
    #[must_use]
    pub fn new(base: MaterialEvaluator, correction: LinearEvaluator, units_per_logit: i64) -> Self {
        Self {
            base,
            correction,
            units_per_logit,
        }
    }

    /// The theory at its own constants with no correction yet, which is the
    /// floor an untrained residual stands on.
    #[must_use]
    pub fn unfitted(pack: CardPack) -> Self {
        Self::new(
            MaterialEvaluator::new(pack.clone()),
            LinearEvaluator::new(pack, LinearModel::zeros()),
            SCORE_PER_LOGIT,
        )
    }
}

impl SearchEvaluator<SimulationEvaluationObservation> for ResidualEvaluator {
    fn evaluate(
        &self,
        observation: &SimulationEvaluationObservation,
        perspective: PlayerId,
    ) -> SearchScore {
        // A terminal is a fact and not a value, and both halves report it the
        // same way. Summing two of them would put a win at twice a win and
        // leave the band, so the base's answer stands alone.
        if observation.view.terminal.is_some() {
            return self.base.evaluate(observation, perspective);
        }
        let base = self.base.evaluate(observation, perspective).value();
        let raw = i64::from(self.correction.evaluate(observation, perspective).value());
        let correction = raw.saturating_mul(self.units_per_logit) / SCORE_PER_LOGIT;
        let scaled =
            i32::try_from(correction).unwrap_or(if correction > 0 { i32::MAX } else { i32::MIN });
        SearchScore::heuristic(base.saturating_add(scaled))
    }
}

#[cfg(test)]
#[path = "residual_tests.rs"]
mod residual_tests;

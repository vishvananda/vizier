//! What a captured position is worth, as a number a value model can be
//! fitted against.
//!
//! The first run labelled every position in a game with that game's result.
//! Nothing in such a corpus separates a good position from a bad one inside a
//! game, so the only signal that separates labels at all is which decks were
//! playing, and the fit learned the decks: its largest weights were card
//! identities, and as a leaf value that is worse than useless, because it
//! barely varies across the decisions a search is choosing between.
//!
//! The search already computes a value at every decision and throws it away.
//! Blending it into the game result gives each position a target that differs
//! from its neighbours, which is the gradient the model never had:
//! `y_n = z` at the end of a chain and `y_i = λ·y_{i+1} + (1−λ)·h_i` above it.
//!
//! Two details the plan is specific about. The search's value is mapped into
//! a probability by a **fitted** logistic link rather than a chosen constant,
//! or the target carries the material evaluator's own scale into the fit. And
//! a value from a search that completed nothing is absent, not zero.

use std::collections::BTreeMap;

use super::corpus::Row;

/// Score units one logit input is scaled by before the link. The fitted
/// scale absorbs whatever this is not; it only keeps the gradient descent
/// away from the flat tails on the first step.
const SCORE_UNIT: f32 = 1_000.0;

/// A fitted map from a backed-up search score to a win probability.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct LogisticLink {
    pub scale: f32,
    pub offset: f32,
}

impl Default for LogisticLink {
    fn default() -> Self {
        Self {
            scale: 1.0,
            offset: 0.0,
        }
    }
}

impl LogisticLink {
    /// The probability the acting seat wins, given the value its search
    /// backed up.
    #[must_use]
    pub fn probability(self, score: i32) -> f32 {
        sigmoid(self.logit(score))
    }

    /// How many score units one logit is worth under this link, which is
    /// what a residual needs to add a fitted correction to the theory it
    /// corrects. Two values can only be summed in units they share.
    #[must_use]
    pub fn units_per_logit(self) -> i64 {
        if self.scale.abs() < f32::EPSILON {
            return 1;
        }
        #[expect(
            clippy::cast_possible_truncation,
            reason = "a fitted scale keeps this in the hundreds"
        )]
        let units = (SCORE_UNIT / self.scale) as i64;
        units.max(1)
    }

    /// The same map stopped one step short of the sigmoid.
    ///
    /// A residual fit needs this rather than the probability: the learned
    /// correction is added to the theory *in logit space*, where the two are
    /// commensurable and the gradient of the sum is the gradient of the
    /// part, and only their sum is squashed.
    #[must_use]
    pub fn logit(self, score: i32) -> f32 {
        #[expect(
            clippy::cast_precision_loss,
            reason = "a search score is far below the f32 integer limit"
        )]
        let value = score as f32;
        self.scale.mul_add(value / SCORE_UNIT, self.offset)
    }

    /// The probability this row's viewer wins. A row whose viewer was not
    /// the actor takes the complement, which is exact in a two-player game
    /// and is what keeps one link serving both seats.
    #[must_use]
    pub fn row_probability(self, row: &Row) -> Option<f32> {
        let root = row.root?;
        let acting = self.probability(root.score);
        Some(if row.viewer == row.actor {
            acting
        } else {
            1.0 - acting
        })
    }

    /// Fits the link against the game results, on the rows whose viewer was
    /// the actor so that score and label share an orientation.
    #[must_use]
    pub fn fit(rows: &[Row], steps: u64, rate: f32) -> Self {
        // Training rows only. Two parameters is not much to leak, but the
        // targets it produces are what validation and test are scored
        // against, and a held-out number should not have seen held-out rows
        // in any form.
        let samples: Vec<(f32, f32)> = rows
            .iter()
            .filter(|row| super::train::in_training(row))
            .filter(|row| row.viewer == row.actor)
            .filter_map(|row| {
                #[expect(
                    clippy::cast_precision_loss,
                    reason = "a search score is far below the f32 integer limit"
                )]
                let value = row.root?.score as f32 / SCORE_UNIT;
                Some((value, row.label()?))
            })
            .collect();
        Self::fit_samples(&samples, steps, rate)
    }

    /// Fits a link to whatever pairs a caller measured, each a score in
    /// [`SearchScore`](vizier_magic::bot_search::SearchScore) units against the
    /// probability it should have predicted.
    ///
    /// A link belongs to the quantity it was fitted on. The search's
    /// backed-up value and the theory's static value are both scores and are
    /// not the same distribution, so a link fitted on one and applied to the
    /// other is miscalibrated -- which is what the first residual did, and
    /// its base then read worse than a constant predictor.
    #[must_use]
    pub fn fit_scores(samples: &[(i32, f32)], steps: u64, rate: f32) -> Self {
        let scaled: Vec<(f32, f32)> = samples
            .iter()
            .map(|(score, label)| {
                #[expect(
                    clippy::cast_precision_loss,
                    reason = "a search score is far below the f32 integer limit"
                )]
                let value = *score as f32 / SCORE_UNIT;
                (value, *label)
            })
            .collect();
        Self::fit_samples(&scaled, steps, rate)
    }

    fn fit_samples(samples: &[(f32, f32)], steps: u64, rate: f32) -> Self {
        if samples.is_empty() {
            return Self::default();
        }
        #[expect(
            clippy::cast_precision_loss,
            reason = "row counts are far below the f32 integer limit"
        )]
        let count = samples.len() as f32;
        let mut link = Self::default();
        for step in 0..steps {
            #[expect(
                clippy::cast_precision_loss,
                reason = "the step count is small and only scales a learning rate"
            )]
            let pace = rate / (1.0 + step as f32 * 0.05);
            let mut scale_gradient = 0.0_f32;
            let mut offset_gradient = 0.0_f32;
            for (value, label) in samples {
                let error = label - sigmoid(link.scale.mul_add(*value, link.offset));
                scale_gradient += error * value;
                offset_gradient += error;
            }
            link.scale += pace * scale_gradient / count;
            link.offset += pace * offset_gradient / count;
        }
        link
    }

    /// The link's own log loss against the game results, beside the loss of
    /// predicting the base rate. A link that does not beat the base rate has
    /// found no relation between the search's value and who won.
    #[must_use]
    pub fn calibration(self, rows: &[Row]) -> (f32, f32) {
        let labels: Vec<(f32, f32)> = rows
            .iter()
            .filter(|row| row.viewer == row.actor)
            .filter_map(|row| Some((self.row_probability(row)?, row.label()?)))
            .collect();
        if labels.is_empty() {
            return (f32::NAN, f32::NAN);
        }
        #[expect(
            clippy::cast_precision_loss,
            reason = "row counts are far below the f32 integer limit"
        )]
        let count = labels.len() as f32;
        let rate = labels.iter().map(|(_, label)| label).sum::<f32>() / count;
        let fitted = labels
            .iter()
            .map(|(probability, label)| log_loss(*probability, *label))
            .sum::<f32>()
            / count;
        let base = labels
            .iter()
            .map(|(_, label)| log_loss(rate, *label))
            .sum::<f32>()
            / count;
        (fitted, base)
    }
}

/// How many rows carry a value the search actually completed.
#[must_use]
pub fn with_values(rows: &[Row]) -> usize {
    rows.iter().filter(|row| row.root.is_some()).count()
}

/// One target per row, in the rows' own order.
///
/// Rows are chained by game and viewer and walked back from the end: the last
/// captured position of a chain takes the game's result, and each earlier one
/// takes `w·y_{i+1} + (1−w)·h_i` with `w = λ^gap`, where `gap` is how many
/// decisions separate the two rows. A position whose search completed
/// nothing contributes no `h`, so the blend degenerates to carrying the later
/// target back unchanged rather than mixing in a zero.
///
/// Lambda is per decision, not per captured row. Per row, the horizon a
/// target looks along depended on the capture stride and on how many forced
/// decisions happened to fall between two captures -- the median gap is two
/// decisions and the ninetieth percentile fourteen -- so two corpora captured
/// at different strides were fitted against different quantities.
#[must_use]
pub fn targets(rows: &[Row], link: LogisticLink, lambda: f32) -> Vec<f32> {
    let lambda = lambda.clamp(0.0, 1.0);
    let mut out = vec![0.0_f32; rows.len()];
    for chain in chains(rows).values() {
        let mut carried: Option<(f32, u32)> = None;
        for index in chain.iter().rev() {
            let row = &rows[*index];
            let target = match carried {
                // The end of a chain takes the game's result, or, for a game
                // that was cut off before it had one, the search's own value
                // at its last row. A row with neither has no target at all
                // and is marked so, rather than being given a draw.
                None => row
                    .label()
                    .or_else(|| link.row_probability(row))
                    .unwrap_or(f32::NAN),
                Some((later, at)) => {
                    let gap = i32::try_from(at.saturating_sub(row.decision)).unwrap_or(i32::MAX);
                    let weight = lambda.powi(gap);
                    link.row_probability(row)
                        .map_or(later, |here| weight.mul_add(later, (1.0 - weight) * here))
                }
            };
            out[*index] = target;
            // A chain's end with no value leaves the rows before it to find
            // one of their own, so an unfinished game's rows are targeted
            // from its last search value backwards.
            if !target.is_nan() {
                carried = Some((target, row.decision));
            }
        }
    }
    out
}

/// Row indices grouped by the chain they belong to, each in decision order.
fn chains(rows: &[Row]) -> BTreeMap<(u32, u32), Vec<usize>> {
    let mut out: BTreeMap<(u32, u32), Vec<usize>> = BTreeMap::new();
    for (index, row) in rows.iter().enumerate() {
        out.entry((row.game, row.viewer)).or_default().push(index);
    }
    for chain in out.values_mut() {
        chain.sort_by_key(|index| rows[*index].decision);
    }
    out
}

/// How far a set of targets spreads, which is the whole point of computing
/// them: a corpus labelled only by the game result has one target per game
/// per seat and therefore nothing to learn from within a game.
#[must_use]
pub fn spread(targets: &[f32]) -> f32 {
    let targets: Vec<f32> = targets
        .iter()
        .copied()
        .filter(|target| !target.is_nan())
        .collect();
    if targets.len() < 2 {
        return 0.0;
    }
    #[expect(
        clippy::cast_precision_loss,
        reason = "row counts are far below the f32 integer limit"
    )]
    let count = targets.len() as f32;
    let mean = targets.iter().sum::<f32>() / count;
    (targets
        .iter()
        .map(|target| (target - mean) * (target - mean))
        .sum::<f32>()
        / count)
        .sqrt()
}

pub fn sigmoid(logit: f32) -> f32 {
    1.0 / (1.0 + (-logit.clamp(-30.0, 30.0)).exp())
}

pub fn log_loss(probability: f32, label: f32) -> f32 {
    let clamped = probability.clamp(1e-6, 1.0 - 1e-6);
    -(label * clamped.ln() + (1.0 - label) * (1.0 - clamped).ln())
}

#[cfg(test)]
#[path = "learn_label_tests.rs"]
mod learn_label_tests;

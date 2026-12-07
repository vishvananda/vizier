//! Fits the hand-written theory's own constants.
//!
//! The [search agent plan](../../../../design/bot-search-agent.md) has asked
//! for "weights fitted from play rather than chosen" since it was written.
//! This is that: the same reading of a board, the same dozen or so terms, and
//! numbers that come from games instead of from judgement.
//!
//! It is a control and a floor, not the strength path. Its ceiling is the
//! best evaluator expressible in these terms, which is close to the
//! hand-tuned one; the plausible gain is the miscalibration that repricing
//! life alone already showed. Its lasting jobs are to be the baseline the
//! sparse model has to beat before anyone believes the sparse model learned
//! anything, and to be a value that is always computable.
//!
//! Two notes on the arithmetic. The fit standardizes each term before the
//! descent, because a life total and a keyword count differ by two orders of
//! magnitude and a shared learning rate would otherwise chase the largest.
//! And the fitted intercept is dropped: it shifts every leaf by the same
//! amount, which no minimax comparison can see, and `MaterialWeights` has no
//! term for it.

use vizier_magic::bot_search::{MATERIAL_SCALE, MaterialTerm, MaterialWeights};

use super::corpus::Row;
use super::label::{log_loss, sigmoid};

/// What a material fit produced.
pub struct FittedMaterial {
    pub weights: MaterialWeights,
    /// Held-out log loss against the game result.
    pub loss: f32,
    /// The same for the constant predictor.
    pub baseline_loss: f32,
    pub accuracy: f32,
}

// The split is [`super::train`]'s own rather than a copy of its constant.
// A copy is how two fits end up measured on different matchups: this module
// had one, and it would have kept the old residue class when the trainer's
// changed.
use super::train::{held_out, in_training};

/// Each term's mean and standard deviation over the training rows.
struct Standardizer {
    mean: [f64; MaterialTerm::COUNT],
    spread: [f64; MaterialTerm::COUNT],
}

impl Standardizer {
    fn of(rows: &[&Row]) -> Self {
        let mut mean = [0.0_f64; MaterialTerm::COUNT];
        let mut spread = [1.0_f64; MaterialTerm::COUNT];
        let count = rows.len();
        if count == 0 {
            return Self { mean, spread };
        }
        #[expect(
            clippy::cast_precision_loss,
            reason = "row counts are far below the f64 integer limit"
        )]
        let total = count as f64;
        for row in rows {
            for (term, value) in row.features.iter().enumerate().take(MaterialTerm::COUNT) {
                mean[term] += f64::from(*value) / total;
            }
        }
        let mut variance = [0.0_f64; MaterialTerm::COUNT];
        for row in rows {
            for (term, value) in row.features.iter().enumerate().take(MaterialTerm::COUNT) {
                let centered = f64::from(*value) - mean[term];
                variance[term] += centered * centered / total;
            }
        }
        for (slot, value) in variance.iter().enumerate() {
            // A term that never varies in this corpus has nothing to fit, so
            // it keeps a unit spread and a coefficient that stays at zero.
            spread[slot] = value.sqrt().max(1e-6);
        }
        Self { mean, spread }
    }

    fn apply(&self, features: &[i32], into: &mut [f64; MaterialTerm::COUNT]) {
        for (term, slot) in into.iter_mut().enumerate() {
            let raw = features.get(term).copied().unwrap_or(0);
            *slot = (f64::from(raw) - self.mean[term]) / self.spread[term];
        }
    }
}

/// Fits the theory's constants by logistic regression against `targets`.
#[must_use]
pub fn fit(rows: &[Row], targets: &[f32], epochs: u64, rate: f64) -> FittedMaterial {
    let training: Vec<usize> = (0..rows.len())
        .filter(|index| in_training(&rows[*index]))
        .collect();
    if training.is_empty() {
        return FittedMaterial {
            weights: MaterialWeights::DEFAULT,
            loss: f32::NAN,
            baseline_loss: f32::NAN,
            accuracy: f32::NAN,
        };
    }
    let sample: Vec<&Row> = training.iter().map(|index| &rows[*index]).collect();
    let standardizer = Standardizer::of(&sample);
    let coefficients = descend(rows, &training, targets, (&standardizer, epochs, rate));
    let weights = quantize(rows, &standardizer, &coefficients);
    let (loss, accuracy) = evaluate(rows, &weights);
    FittedMaterial {
        weights,
        loss,
        baseline_loss: baseline(rows),
        accuracy,
    }
}

/// Gradient descent over the standardized terms.
fn descend(
    rows: &[Row],
    training: &[usize],
    targets: &[f32],
    descent: (&Standardizer, u64, f64),
) -> [f64; MaterialTerm::COUNT] {
    let (standardizer, epochs, rate) = descent;
    let mut coefficients = [0.0_f64; MaterialTerm::COUNT];
    let mut scratch = [0.0_f64; MaterialTerm::COUNT];
    #[expect(
        clippy::cast_precision_loss,
        reason = "row counts are far below the f64 integer limit"
    )]
    let count = training.len() as f64;
    for epoch in 0..epochs {
        #[expect(
            clippy::cast_precision_loss,
            reason = "the epoch count is small and only scales a learning rate"
        )]
        let pace = rate / (1.0 + epoch as f64 * 0.1);
        let mut gradient = [0.0_f64; MaterialTerm::COUNT];
        for index in training {
            let row = &rows[*index];
            standardizer.apply(&row.features, &mut scratch);
            let logit: f64 = coefficients
                .iter()
                .zip(&scratch)
                .map(|(weight, value)| weight * value)
                .sum();
            let known = targets
                .get(*index)
                .copied()
                .filter(|target| !target.is_nan());
            let Some(target) = known.or_else(|| row.label()).map(f64::from) else {
                continue;
            };
            let error = target - f64::from(sigmoid(as_f32(logit)));
            for (slot, value) in gradient.iter_mut().zip(&scratch) {
                *slot += error * value;
            }
        }
        for (weight, step) in coefficients.iter_mut().zip(&gradient) {
            *weight += pace * step / count;
        }
    }
    coefficients
}

/// Turns standardized coefficients into integer weights, rescaled so the
/// fitted evaluator's numbers sit on the same scale as the hand-tuned one's.
/// Any positive rescaling leaves every minimax comparison unchanged, so the
/// scale is chosen for readability alone.
fn quantize(
    rows: &[Row],
    standardizer: &Standardizer,
    coefficients: &[f64; MaterialTerm::COUNT],
) -> MaterialWeights {
    let raw: Vec<f64> = coefficients
        .iter()
        .zip(&standardizer.spread)
        .map(|(weight, spread)| weight / spread)
        .collect();
    let scale = matching_scale(rows, &raw);
    let mut weights = MaterialWeights::from_fixed([0; MaterialTerm::COUNT]);
    for (term, value) in MaterialTerm::ALL.into_iter().zip(&raw) {
        #[expect(
            clippy::cast_possible_truncation,
            reason = "the product is clamped into i64 before truncation"
        )]
        let fixed = (value * scale * as_f64(MATERIAL_SCALE))
            .clamp(-9.0e18, 9.0e18)
            .round() as i64;
        weights.set_fixed(term, fixed);
    }
    weights
}

/// The multiplier that puts the fitted value's typical magnitude where the
/// hand-tuned theory's is.
fn matching_scale(rows: &[Row], raw: &[f64]) -> f64 {
    let mut fitted: Vec<f64> = Vec::with_capacity(rows.len());
    let mut asserted: Vec<f64> = Vec::with_capacity(rows.len());
    for row in rows {
        let mut fitted_value = 0.0_f64;
        let mut asserted_value = 0.0_f64;
        for (term, weight) in MaterialTerm::ALL.into_iter().zip(raw) {
            let count = f64::from(row.features.get(term.index()).copied().unwrap_or(0));
            fitted_value += weight * count;
            asserted_value += as_f64(term.asserted()) * count;
        }
        fitted.push(fitted_value.abs());
        asserted.push(asserted_value.abs());
    }
    let typical = |mut values: Vec<f64>| -> f64 {
        if values.is_empty() {
            return 1.0;
        }
        values.sort_by(f64::total_cmp);
        values[values.len() * 99 / 100].max(1e-9)
    };
    typical(asserted) / typical(fitted)
}

/// Held-out loss and accuracy of the fitted theory, read through its own
/// arithmetic so the number describes the evaluator that will play.
fn evaluate(rows: &[Row], weights: &MaterialWeights) -> (f32, f32) {
    // Only rows with an outcome can be scored against one.
    let held: Vec<&Row> = rows
        .iter()
        .filter(|row| held_out(row) && row.label().is_some())
        .collect();
    if held.is_empty() {
        return (f32::NAN, f32::NAN);
    }
    let values: Vec<f64> = held.iter().map(|row| value(row, weights)).collect();
    let link = fit_scalar_link(&values, &held);
    let mut total = 0.0_f32;
    let mut correct = 0_u64;
    for (row, value) in held.iter().zip(&values) {
        let probability = sigmoid(as_f32(link * value));
        let label = outcome(row);
        total += log_loss(probability, label);
        if (probability >= 0.5) == (label >= 0.5) {
            correct += 1;
        }
    }
    #[expect(
        clippy::cast_precision_loss,
        reason = "row counts are far below the f32 integer limit"
    )]
    let count = held.len() as f32;
    #[expect(
        clippy::cast_precision_loss,
        reason = "row counts are far below the f32 integer limit"
    )]
    let hits = correct as f32;
    (total / count, hits / count)
}

/// The one free scalar that turns a held-out value into a probability. It is
/// fitted on the held-out rows themselves, which would flatter a rich model
/// but cannot flatter a single scalar.
fn fit_scalar_link(values: &[f64], rows: &[&Row]) -> f64 {
    let mut link = 1.0 / 1_000.0;
    #[expect(
        clippy::cast_precision_loss,
        reason = "row counts are far below the f64 integer limit"
    )]
    let count = rows.len().max(1) as f64;
    for _ in 0..400 {
        let mut gradient = 0.0_f64;
        for (row, value) in rows.iter().zip(values) {
            let error = f64::from(outcome(row)) - f64::from(sigmoid(as_f32(link * value)));
            gradient += error * value;
        }
        link += 1e-6 * gradient / count;
    }
    link
}

/// The theory's score for a captured row, as the evaluator would report it.
///
/// A row carries the counts and not the score, so this is the one place that
/// turns one back into the other; a residual fit needs it to know what it is
/// correcting.
pub fn row_value(row: &Row, weights: &MaterialWeights) -> i32 {
    let clamped = value(row, weights).clamp(f64::from(i32::MIN), f64::from(i32::MAX));
    #[expect(
        clippy::cast_possible_truncation,
        reason = "clamped into the i32 range on the line above"
    )]
    let score = clamped as i32;
    score
}

fn value(row: &Row, weights: &MaterialWeights) -> f64 {
    MaterialTerm::ALL
        .into_iter()
        .map(|term| {
            let count = i64::from(row.features.get(term.index()).copied().unwrap_or(0));
            as_f64(weights.contribution(term, count))
        })
        .sum()
}

fn baseline(rows: &[Row]) -> f32 {
    // Only rows with an outcome can be scored against one.
    let held: Vec<&Row> = rows
        .iter()
        .filter(|row| held_out(row) && row.label().is_some())
        .collect();
    if held.is_empty() {
        return f32::NAN;
    }
    #[expect(
        clippy::cast_precision_loss,
        reason = "row counts are far below the f32 integer limit"
    )]
    let count = held.len() as f32;
    let rate = held.iter().map(|row| outcome(row)).sum::<f32>() / count;
    held.iter()
        .map(|row| log_loss(rate, outcome(row)))
        .sum::<f32>()
        / count
}

/// The outcome of a row already filtered to those that have one.
fn outcome(row: &Row) -> f32 {
    row.label().unwrap_or(0.5)
}

#[expect(
    clippy::cast_possible_truncation,
    reason = "a logit's precision past f32 does not change a probability"
)]
fn as_f32(value: f64) -> f32 {
    value as f32
}

#[expect(
    clippy::cast_precision_loss,
    reason = "a weight is far below the f64 integer limit"
)]
const fn as_f64(value: i64) -> f64 {
    value as f64
}

#[cfg(test)]
#[path = "learn_material_tests.rs"]
mod learn_material_tests;

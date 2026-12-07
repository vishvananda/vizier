//! Fits the sparse linear value model by logistic regression on self-play,
//! and reports whether the fit found anything a hand-written feature set
//! could not.
//!
//! The fit runs against the per-position targets [`super::label`] builds, not
//! against the game result alone. The loss it reports is still measured
//! against the game result, so the number stays comparable with the first
//! run's 0.6455, and the loss against the blended target is reported beside
//! it as the quantity the descent actually minimized.
//!
//! The split is by matchup, never by position: positions inside one game
//! share their label and most of their board, and a matchup played a handful
//! of times nearly determines its own winner, so a model asked about a
//! held-out game of a trained matchup can answer by recognizing the decks. A
//! first corpus of nineteen decided games scored 0.99 held out that way,
//! which measured memory and not value.

use vizier_magic::bot_search::features::{Family, TOKEN_SLOTS};
use vizier_magic::bot_search::{LinearModel, WeightBuffer};

use super::corpus::Row;
use super::label::log_loss;
use super::label::sigmoid;
use super::schema::Schema;

/// Matchups are split into three by their index modulo this: one residue is
/// the test split, one the validation split, the rest are trained on.
const SPLIT_MODULUS: u16 = 5;

/// Which part of a corpus a row belongs to.
///
/// Three parts, by matchup, because a hyperparameter chosen on the split it
/// is then reported on is a number that has been fitted to that split. The
/// first rate sweep did exactly that: it picked the setting with the best
/// held-out loss and reported that loss. Validation is where settings are
/// chosen and training stops; test is read to report and never to choose.
///
/// The old "seen matchup" diagnostic withheld a fifth of every training
/// matchup's games to measure memorisation. At a few hundred games that was
/// a fifth of the data spent on a diagnostic, and the validation split,
/// being matchup-disjoint, is the honest measure of the same thing.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Split {
    Train,
    Validation,
    Test,
}

impl Split {
    #[must_use]
    pub const fn of(row: &Row) -> Self {
        match row.matchup % SPLIT_MODULUS {
            0 => Self::Test,
            1 => Self::Validation,
            _ => Self::Train,
        }
    }
}

/// Whether a row is trained on. Anything fitted alongside the model -- a
/// link, a base, a penalty's slot counts -- must use exactly these rows, or
/// the validation and test numbers are not held out.
#[must_use]
pub const fn in_training(row: &Row) -> bool {
    matches!(Split::of(row), Split::Train)
}

/// The rate `Penalty` strengths are stated at.
///
/// Shrinkage is applied per update, so it has to scale with the step or the
/// learning rate silently doubles as a regularisation strength. It did: the
/// first sweep lowered the rate fifty-fold and, with a fixed per-update
/// decay, raised the regularisation fifty-fold relative to the gradient, so
/// "best rate" and "best regularisation" were one confounded number. At this
/// rate the old behaviour is reproduced exactly.
const REFERENCE_RATE: f32 = 0.05;

/// How hard a family is pulled back toward zero, before the slot's own
/// frequency is taken into account.
///
/// The two are not equal and should not be. A characteristic family prices a
/// fact that occurs in every deck, so a corpus supports its weight; an
/// identity family prices a named card, which a corpus of a few hundred games
/// has seen a handful of times, and the first run's largest weights were
/// exactly those. The identity families are still fitted, because a card the
/// corpus knows well does carry information the characteristics miss; they are
/// fitted as a correction on top of the characteristics rather than as the
/// signal.
#[derive(Debug, Clone, Copy)]
pub struct Penalty {
    pub identity: f32,
    pub characteristic: f32,
}

impl Default for Penalty {
    fn default() -> Self {
        Self {
            identity: 4.0,
            characteristic: 0.05,
        }
    }
}

/// One shrinkage strength per slot, applied at every update the slot takes
/// part in, scaled by the step against [`REFERENCE_RATE`].
///
/// The strength divides by the square of how often the corpus touched the
/// slot, so that a slot's *total* shrink over an epoch falls as it is seen
/// more: at the reference rate a slot in twenty rows loses a sixth of its
/// weight an epoch, and one in a hundred thousand loses nothing measurable.
/// That is the shrinkage the plan asks for, and it is what turns identity
/// from the signal into a correction.
#[must_use]
pub fn decay_table(rows: &[Row], schema: &Schema, penalty: Penalty) -> Vec<f32> {
    let mut seen = vec![0_u32; TOKEN_SLOTS];
    for row in rows.iter().filter(|row| in_training(row)) {
        for slot in &row.slots {
            seen[*slot as usize] = seen[*slot as usize].saturating_add(1);
        }
    }
    let mut table = vec![0.0_f32; TOKEN_SLOTS];
    for (slot, count) in seen.into_iter().enumerate() {
        if count == 0 {
            continue;
        }
        let index = u32::try_from(slot).unwrap_or(u32::MAX);
        let strength = if schema.is_identity(index) {
            penalty.identity
        } else {
            penalty.characteristic
        };
        #[expect(
            clippy::cast_precision_loss,
            reason = "slot counts are far below the f32 integer limit"
        )]
        let touches = 1.0 + count as f32;
        table[slot] = strength / (touches * touches);
    }
    table
}

/// What a fit produced.
pub struct Fitted {
    pub model: LinearModel,
    /// Log loss on the validation matchups, which is where a setting is
    /// chosen. Never report this as the fit's quality: it has been chosen on.
    pub validation_loss: f32,
    pub validation_accuracy: f32,
    /// Held-out log loss of the constant predictor, the floor any fit must
    /// beat to have learned anything at all.
    pub baseline_loss: f32,
    /// Test log loss against the game result: the number to report.
    pub loss: f32,
    pub accuracy: f32,
    /// Test log loss against the blended target the descent minimized.
    pub target_loss: f32,
    /// How much better the fit is than its base on the test matchups, as a
    /// 95% interval of the mean per-row log-loss gain, resampling whole
    /// matchups. Positive is better than the base.
    ///
    /// Every loss comparison recorded before this was a point estimate over
    /// a few dozen held-out matchups, and differences of a hundredth were
    /// read as findings. A matchup's rows are correlated -- same decks, same
    /// games -- so rows are not the unit of independence; matchups are.
    pub gain_interval: (f32, f32),
}

/// Whether a row belongs to the test matchups, which are read to report and
/// never to choose.
#[must_use]
pub const fn held_out(row: &Row) -> bool {
    matches!(Split::of(row), Split::Test)
}

const fn validating(row: &Row) -> bool {
    matches!(Split::of(row), Split::Validation)
}

/// A deterministic shuffle, so a run reproduces. `rand` is a workspace
/// dependency but a training script does not need a cryptographic stream.
struct Shuffle(u64);

impl Shuffle {
    const fn next(&mut self) -> u64 {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        self.0
    }

    fn permute<T>(&mut self, items: &mut [T]) {
        for index in (1..items.len()).rev() {
            let pick = usize::try_from(self.next() % (index as u64 + 1)).unwrap_or(0);
            items.swap(index, pick);
        }
    }
}

/// The held-out loss of a model that is already fitted.
///
/// Two generations are fitted on two corpora, and a loss measured on a
/// model's own corpus says nothing about the other. Scoring both models on
/// one corpus does, which is what separates a generation that learned more
/// from a generation whose corpus was merely easier.
#[must_use]
pub fn score(rows: &[Row], targets: &[f32], model: &LinearModel) -> Scored {
    let mut result = 0.0_f32;
    let mut against_target = 0.0_f32;
    let mut correct = 0_u64;
    let mut count = 0_u64;
    for (index, row) in rows.iter().enumerate() {
        if !held_out(row) {
            continue;
        }
        let Some(label) = row.label() else {
            continue;
        };
        #[expect(
            clippy::cast_precision_loss,
            reason = "a weight sum is far below the f32 integer limit"
        )]
        let logit = model.raw(&row.slots) as f32 / WEIGHT_SCALE_F32;
        let probability = sigmoid(logit);
        result += log_loss(probability, label);
        let target = targets
            .get(index)
            .copied()
            .filter(|target| !target.is_nan())
            .unwrap_or(label);
        against_target += log_loss(probability, target);
        if (probability >= 0.5) == (label >= 0.5) {
            correct += 1;
        }
        count += 1;
    }
    if count == 0 {
        let (agreement, pairs) = agreement(rows, model);
        return Scored {
            loss: f32::NAN,
            target_loss: f32::NAN,
            accuracy: f32::NAN,
            rows: 0,
            agreement,
            pairs,
        };
    }
    #[expect(
        clippy::cast_precision_loss,
        reason = "row counts are far below the f32 integer limit"
    )]
    let denominator = count as f32;
    #[expect(
        clippy::cast_precision_loss,
        reason = "row counts are far below the f32 integer limit"
    )]
    let hits = correct as f32;
    let (agreement, pairs) = agreement(rows, model);
    Scored {
        loss: result / denominator,
        target_loss: against_target / denominator,
        accuracy: hits / denominator,
        rows: count,
        agreement,
        pairs,
    }
}

/// What scoring an existing model on a corpus measured.
pub struct Scored {
    pub loss: f32,
    pub target_loss: f32,
    pub accuracy: f32,
    pub rows: u64,
    /// The share of contrast pairs the model orders the way the search did.
    ///
    /// This is the only offline figure that asks what a leaf value is for. A
    /// value is not asked to predict who won; it is asked to rank the
    /// candidates a search is choosing between, and a model can do the first
    /// well and the second badly. Half is the coin, and a model below half
    /// is ordering candidates backwards.
    pub agreement: f32,
    pub pairs: u64,
}

/// How often `model` puts the candidate the search chose above the one it
/// ranked lowest.
#[must_use]
pub fn agreement(rows: &[Row], model: &LinearModel) -> (f32, u64) {
    let mut agreed = 0_u64;
    let mut pairs = 0_u64;
    for row in rows.iter().filter(|row| held_out(row)) {
        let Some(pair) = &row.pair else { continue };
        // The search scores a candidate from the seat that is deciding, and
        // a row is one seat's view, so only the deciding seat's rows carry a
        // comparison in the same direction the model reports.
        if row.viewer != row.actor {
            continue;
        }
        for (better, worse) in anchored_pairs(&pair.entries) {
            pairs += 1;
            if model.raw(better) > model.raw(worse) {
                agreed += 1;
            }
        }
    }
    if pairs == 0 {
        return (f32::NAN, 0);
    }
    #[expect(
        clippy::cast_precision_loss,
        reason = "pair counts are far below the f32 integer limit"
    )]
    let share = agreed as f32 / pairs as f32;
    (share, pairs)
}

/// The ranking pairs a set of kept candidates actually supports: the chosen
/// candidate against each one it is known to beat.
///
/// Alpha-beta makes the chosen candidate's value exact and every other
/// candidate's an upper bound -- a candidate that failed low is known to be
/// no better than alpha and nothing more. So "chosen above other" is a fact
/// and "other above other" is a comparison of two bounds, which says nothing.
/// An earlier version of this trained on every pair among the kept
/// candidates, and most of its fifteen constraints a decision were that
/// noise. Ties with the chosen value are skipped: a bound equal to the exact
/// value orders nothing.
pub fn anchored_pairs(entries: &[(Vec<u32>, i32)]) -> impl Iterator<Item = (&[u32], &[u32])> {
    let best = entries
        .iter()
        .enumerate()
        .max_by(|(left_index, left), (right_index, right)| {
            // First of equal maxima, as the search breaks ties.
            left.1.cmp(&right.1).then(right_index.cmp(left_index))
        })
        .map(|(index, _)| index);
    entries
        .iter()
        .enumerate()
        .filter_map(move |(index, (slots, value))| {
            let anchor = best?;
            let (best_slots, best_value) = &entries[anchor];
            (index != anchor && value < best_value)
                .then_some((best_slots.as_slice(), slots.as_slice()))
        })
}

/// A 95% interval on a mean over clusters, each given as a sum and a count,
/// by resampling whole clusters with a fixed seed so a rerun reproduces.
///
/// The mean is per row, weighted by each resampled cluster's row count,
/// because that is the quantity the loss reports.
#[must_use]
pub fn bootstrap_mean(clusters: &[(f64, u64)]) -> (f32, f32) {
    if clusters.len() < 2 {
        return (f32::NAN, f32::NAN);
    }
    let mut shuffle = Shuffle(0x5EED_D0E5_0BAD_CAFE);
    let mut means = Vec::with_capacity(1_000);
    for _ in 0..1_000 {
        let (mut sum, mut count) = (0.0_f64, 0_u64);
        for _ in 0..clusters.len() {
            let pick = usize::try_from(shuffle.next() % clusters.len() as u64).unwrap_or(0);
            sum += clusters[pick].0;
            count += clusters[pick].1;
        }
        if count > 0 {
            #[expect(
                clippy::cast_precision_loss,
                reason = "row counts are far below the f64 integer limit"
            )]
            means.push(sum / count as f64);
        }
    }
    means.sort_by(f64::total_cmp);
    let at = |share: f64| {
        #[expect(
            clippy::cast_possible_truncation,
            clippy::cast_sign_loss,
            clippy::cast_precision_loss,
            reason = "an index into a thousand sorted means"
        )]
        let index = ((means.len() as f64 - 1.0) * share).round() as usize;
        #[expect(clippy::cast_possible_truncation, reason = "a log-loss difference")]
        let value = means[index] as f32;
        value
    };
    (at(0.025), at(0.975))
}

/// The weight scale as a float, for the one place that reads integer weights
/// back into a logit.
#[expect(
    clippy::cast_precision_loss,
    reason = "the scale is a small power of two"
)]
const WEIGHT_SCALE_F32: f32 = vizier_magic::bot_search::WEIGHT_SCALE as f32;

/// How a fit is run: the corpus, its per-position targets, and the descent.
pub struct Fit<'a> {
    pub rows: &'a [Row],
    /// How hard the fit is pulled toward ordering a decision's candidates as
    /// the search ordered them, against predicting the outcome from a
    /// position on its own. Zero fits the outcome alone, which is what every
    /// generation before this did.
    ///
    /// The two are different tasks and the difference is the whole of the
    /// program's trouble. A search never asks what a position is worth; it
    /// asks which of two positions one ply apart is worth more. Fitted on
    /// outcomes alone, a model ordered the search's widest contrast 55% of
    /// the time against the hand-written evaluator's 83%, and lost to it
    /// while scoring a better log loss.
    pub rank: f32,
    /// One target per row, from [`super::label::targets`].
    pub targets: &'a [f32],
    /// One multiplicative decay per slot, from [`decay_table`]. An empty
    /// table applies the uniform decay the fit used before families were
    /// priced apart.
    pub decay: &'a [f32],
    /// One logit per row that the fit does not have to earn: the
    /// hand-written theory's own reading of the position, mapped through the
    /// same link the targets use. An empty table fits from zero, which is
    /// what every generation before this did.
    ///
    /// With it the model is a **correction**. Four offline measurements and
    /// two arenas agreed that a fit from scratch orders decisions worse than
    /// the theory does however well it scores, so the useful question is not
    /// whether a corpus can rediscover the theory but whether it holds
    /// anything the theory is missing. Offsetting the logit asks exactly
    /// that: a correction of zero reproduces the theory, and the descent only
    /// moves where the theory is wrong.
    pub base: &'a [f32],
    /// Passes at most. The fit keeps the pass with the best validation loss
    /// and stops once two passes in a row fail to improve on it, so this is
    /// a ceiling rather than a setting to sweep.
    ///
    /// The first sweep found every extra pass worse at every rate below
    /// 0.005, which is overfitting read from the outside; choosing the pass
    /// on validation turns that from a hyperparameter into a stopping rule.
    pub epochs: u64,
    pub rate: f32,
}

/// Passes without improvement on validation before a fit stops.
const PATIENCE: u64 = 2;

impl Fit<'_> {
    /// Fits on every training row.
    #[must_use]
    pub fn run(&self) -> Fitted {
        self.filtered(|_| true)
    }

    /// As [`Self::run`], keeping only the slots a predicate admits. The
    /// ablation and the identity control use this to drop families without
    /// recapturing the corpus.
    #[must_use]
    pub fn filtered<F: Fn(u32) -> bool>(&self, keep: F) -> Fitted {
        let mut buffer = WeightBuffer::new();
        let mut order: Vec<usize> = (0..self.rows.len())
            .filter(|index| in_training(&self.rows[*index]))
            .collect();
        let mut shuffle = Shuffle(0x2545_f491_4f6c_dd1d);
        let mut scratch = Vec::with_capacity(256);
        let mut pair = (Vec::with_capacity(256), Vec::with_capacity(256));
        let mut best: Option<(f32, WeightBuffer)> = None;
        let mut stale = 0_u64;
        for epoch in 0..self.epochs {
            shuffle.permute(&mut order);
            // A decaying rate: the first pass moves far, later passes settle.
            #[expect(
                clippy::cast_precision_loss,
                reason = "the epoch count is small and only scales a learning rate"
            )]
            let step = self.rate / (1.0 + epoch as f32 * 0.5);
            for index in &order {
                let row = &self.rows[*index];
                scratch.clear();
                scratch.extend(row.slots.iter().copied().filter(|slot| keep(*slot)));
                // A row with no target -- a cut-off game's row after its last
                // search value -- still carries candidate pairs worth ranking.
                if let Some(target) = self.target(*index) {
                    let probability = sigmoid(self.base(*index) + buffer.logit(&scratch));
                    let gradient = target - probability;
                    buffer.update_with(&scratch, step * gradient, |slot| self.shrink(slot, step));
                }
                self.rank_step(&mut buffer, row, &keep, step, &mut pair);
            }
            let (validation, _) = self.evaluate(&buffer, &keep, validating);
            // A corpus with no validation matchups cannot stop early; it runs
            // every pass and keeps the last, as fits did before.
            if validation.is_nan() {
                continue;
            }
            if best.as_ref().is_none_or(|(loss, _)| validation < *loss) {
                best = Some((validation, buffer.clone()));
                stale = 0;
            } else {
                stale += 1;
                if stale >= PATIENCE {
                    break;
                }
            }
        }
        if let Some((_, kept)) = best {
            buffer = kept;
        }
        let model = buffer.quantize().unwrap_or_else(|_| LinearModel::zeros());
        let (loss, accuracy) = self.evaluate(&buffer, &keep, held_out);
        let (validation_loss, validation_accuracy) = self.evaluate(&buffer, &keep, validating);
        let target_loss = self.held_out_target_loss(&buffer, &keep);
        Fitted {
            model,
            validation_loss,
            validation_accuracy,
            baseline_loss: self.baseline(),
            loss,
            accuracy,
            target_loss,
            gain_interval: self.gain_interval(&buffer, &keep),
        }
    }

    /// The multiplicative shrink one update applies to a slot, scaled by the
    /// step so that regularisation and learning rate are separate settings.
    fn shrink(&self, slot: u32, step: f32) -> f32 {
        let strength = self.decay.get(slot as usize).copied().unwrap_or(0.0);
        (1.0 - strength * step / REFERENCE_RATE).clamp(0.0, 1.0)
    }

    /// A 95% interval on the mean per-row log-loss gain over the base on the
    /// test matchups, by resampling whole matchups a thousand times.
    fn gain_interval<F: Fn(u32) -> bool>(&self, buffer: &WeightBuffer, keep: &F) -> (f32, f32) {
        let mut by_matchup: std::collections::BTreeMap<u16, (f64, u64)> =
            std::collections::BTreeMap::new();
        let mut scratch = Vec::with_capacity(256);
        for (index, row) in self.rows.iter().enumerate() {
            if !held_out(row) {
                continue;
            }
            let Some(label) = row.label() else {
                continue;
            };
            scratch.clear();
            scratch.extend(row.slots.iter().copied().filter(|slot| keep(*slot)));
            let base = log_loss(sigmoid(self.base(index)), label);
            let fitted = log_loss(sigmoid(self.base(index) + buffer.logit(&scratch)), label);
            let entry = by_matchup.entry(row.matchup).or_insert((0.0, 0));
            entry.0 += f64::from(base - fitted);
            entry.1 += 1;
        }
        bootstrap_mean(&by_matchup.into_values().collect::<Vec<_>>())
    }

    /// One step toward ordering a decision's two candidates the way the
    /// search ordered them.
    ///
    /// The pair is scored as a single logistic question, "is the chosen
    /// candidate worth more than the rejected one", so the gradient raises
    /// the slots of the one and lowers the slots of the other. Only the
    /// deciding seat's rows carry a pair in the direction the model reports.
    fn rank_step<F: Fn(u32) -> bool>(
        &self,
        buffer: &mut WeightBuffer,
        row: &Row,
        keep: &F,
        step: f32,
        scratch: &mut (Vec<u32>, Vec<u32>),
    ) {
        if self.rank <= 0.0 || row.viewer != row.actor {
            return;
        }
        let Some(pair) = &row.pair else { return };
        // The step is divided among the pairs so `rank` keeps its scale
        // however many candidates a decision kept.
        let constraints = anchored_pairs(&pair.entries).count();
        if constraints == 0 {
            return;
        }
        #[expect(
            clippy::cast_precision_loss,
            reason = "a decision keeps a handful of candidates"
        )]
        let share = step / constraints as f32;
        let (chosen, other) = scratch;
        for (better, worse) in anchored_pairs(&pair.entries) {
            chosen.clear();
            other.clear();
            chosen.extend(better.iter().copied().filter(|slot| keep(*slot)));
            other.extend(worse.iter().copied().filter(|slot| keep(*slot)));
            // Only the correction's own margin is available here: the corpus
            // records a candidate's slots but not the theory's counts for the
            // position it reaches, so a residual cannot be ranked against the
            // sum, and `train` refuses that combination rather than fitting a
            // contradiction.
            let margin = buffer.logit(chosen) - buffer.logit(other);
            let gradient = self.rank * share * (1.0 - sigmoid(margin));
            // The same shrinkage the value step applies. The ranking step used
            // to be unregularised, so a weight the outcome loss kept small
            // could grow without bound through the pairs alone.
            buffer.update_with(chosen, gradient, |slot| self.shrink(slot, step));
            buffer.update_with(other, -gradient, |slot| self.shrink(slot, step));
        }
    }

    /// The theory's logit for one row, or zero where there is no base.
    fn base(&self, index: usize) -> f32 {
        self.base.get(index).copied().unwrap_or(0.0)
    }

    /// The target for one row: the blended value where there is one, the
    /// game result where the corpus carries no targets, and nothing for a
    /// cut-off game's row that no search value reaches.
    fn target(&self, index: usize) -> Option<f32> {
        match self.targets.get(index).copied() {
            Some(target) if target.is_nan() => None,
            Some(target) => Some(target),
            None => self.rows[index].label(),
        }
    }

    /// Loss and accuracy against the game result, over the rows `select`
    /// admits that have one.
    fn evaluate<F: Fn(u32) -> bool>(
        &self,
        buffer: &WeightBuffer,
        keep: &F,
        select: fn(&Row) -> bool,
    ) -> (f32, f32) {
        let mut total = 0.0_f32;
        let mut correct = 0_u64;
        let mut count = 0_u64;
        let mut scratch = Vec::with_capacity(256);
        for (index, row) in self.rows.iter().enumerate() {
            if !select(row) {
                continue;
            }
            let Some(label) = row.label() else {
                continue;
            };
            scratch.clear();
            scratch.extend(row.slots.iter().copied().filter(|slot| keep(*slot)));
            let probability = sigmoid(self.base(index) + buffer.logit(&scratch));
            total += log_loss(probability, label);
            if (probability >= 0.5) == (label >= 0.5) {
                correct += 1;
            }
            count += 1;
        }
        if count == 0 {
            return (f32::NAN, f32::NAN);
        }
        #[expect(
            clippy::cast_precision_loss,
            reason = "sample counts are far below the f32 integer limit in practice"
        )]
        let denominator = count as f32;
        #[expect(
            clippy::cast_precision_loss,
            reason = "sample counts are far below the f32 integer limit in practice"
        )]
        let hits = correct as f32;
        (total / denominator, hits / denominator)
    }

    /// Held-out loss against the blended target, which is what the descent
    /// minimized and therefore the honest measure of whether it converged.
    fn held_out_target_loss<F: Fn(u32) -> bool>(&self, buffer: &WeightBuffer, keep: &F) -> f32 {
        let mut total = 0.0_f32;
        let mut count = 0_u64;
        let mut scratch = Vec::with_capacity(256);
        for (index, row) in self.rows.iter().enumerate() {
            if !held_out(row) {
                continue;
            }
            let Some(target) = self.target(index) else {
                continue;
            };
            scratch.clear();
            scratch.extend(row.slots.iter().copied().filter(|slot| keep(*slot)));
            total += log_loss(sigmoid(self.base(index) + buffer.logit(&scratch)), target);
            count += 1;
        }
        if count == 0 {
            return f32::NAN;
        }
        #[expect(
            clippy::cast_precision_loss,
            reason = "sample counts are far below the f32 integer limit in practice"
        )]
        let denominator = count as f32;
        total / denominator
    }

    /// The loss of predicting the held-out base rate for every position. A
    /// fit that does not beat this has learned nothing.
    fn baseline(&self) -> f32 {
        let held: Vec<f32> = self
            .rows
            .iter()
            .filter(|row| held_out(row))
            .filter_map(Row::label)
            .collect();
        if held.is_empty() {
            return f32::NAN;
        }
        #[expect(
            clippy::cast_precision_loss,
            reason = "sample counts are far below the f32 integer limit in practice"
        )]
        let count = held.len() as f32;
        let rate = held.iter().sum::<f32>() / count;
        held.iter().map(|label| log_loss(rate, *label)).sum::<f32>() / count
    }

    /// Refits without each family in turn and prints how much held-out loss
    /// the removal costs. A family worth nothing is schema that should be
    /// deleted; a family worth a lot is a fact the hand-written evaluator had
    /// better price.
    pub fn report_ablation(&self, schema: &Schema) {
        let full = self.run();
        println!("\nablation, held-out log loss when one family is removed:");
        println!("  {:18} {:>8}  {:>8}", "removed", "loss", "delta");
        println!("  {:18} {:>8.4}  {:>8}", "nothing", full.loss, "-");
        let mut ranked = Vec::new();
        for family in Family::ALL {
            let slots = schema.family_slots(family);
            let reduced = self.filtered(|slot| !slots.contains(&slot));
            ranked.push((reduced.loss - full.loss, family.label(), reduced.loss));
        }
        ranked.sort_unstable_by(|left, right| right.0.total_cmp(&left.0));
        for (delta, family, loss) in ranked {
            println!("  {family:18} {loss:>8.4}  {delta:>+8.4}");
        }
    }
}

#[cfg(test)]
mod tests {
    use super::anchored_pairs;

    /// Only the chosen candidate's value is exact, so it is the only one a
    /// pair may be anchored on; two bounds say nothing about each other.
    #[test]
    fn ranking_pairs_are_anchored_on_the_chosen_candidate() {
        let entries = vec![(vec![1], 10), (vec![2], 30), (vec![3], 30), (vec![4], 5)];
        let pairs: Vec<(Vec<u32>, Vec<u32>)> = anchored_pairs(&entries)
            .map(|(better, worse)| (better.to_vec(), worse.to_vec()))
            .collect();
        // The first of the two thirties is chosen, as the search breaks a
        // tie; the other thirty ties it and orders nothing; ten and five are
        // each below it. Ten against five is two bounds and is not a pair.
        assert_eq!(
            pairs,
            vec![(vec![2], vec![1]), (vec![2], vec![4])],
            "{pairs:?}"
        );
    }

    /// The interval is over matchups, not rows, and says so by its width: a
    /// gain that is all one matchup's is not a gain the others share.
    #[test]
    fn the_gain_interval_resamples_whole_matchups() {
        use super::bootstrap_mean;
        // Every matchup gains, so the interval sits above zero.
        let steady: Vec<(f64, u64)> = (0..20).map(|_| (0.05 * 100.0, 100)).collect();
        let (low, high) = bootstrap_mean(&steady);
        assert!(low > 0.0 && (high - low).abs() < 1e-6, "{low} {high}");
        // One matchup gains a great deal and the rest lose a little: the mean
        // is positive but the interval has to straddle zero.
        let mut lumpy: Vec<(f64, u64)> = (0..19).map(|_| (-0.01 * 100.0, 100)).collect();
        lumpy.push((1.0 * 100.0, 100));
        let (low, high) = bootstrap_mean(&lumpy);
        assert!(low < 0.0 && high > 0.0, "{low} {high}");
        // One cluster is no interval at all.
        assert!(bootstrap_mean(&[(1.0, 1)]).0.is_nan());
    }

    #[test]
    fn candidates_that_all_tie_make_no_pairs() {
        let entries = vec![(vec![1], 7), (vec![2], 7), (vec![3], 7)];
        assert_eq!(anchored_pairs(&entries).count(), 0);
        assert_eq!(anchored_pairs(&[]).count(), 0);
    }
}

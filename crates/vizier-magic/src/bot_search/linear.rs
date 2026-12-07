//! Magic feature encoding and score calibration for the shared linear model.
#[cfg(test)]
use super::FeatureArtifactPins;
use super::features::{Encoder, Selection, TOKEN_SLOTS};
use super::{SearchEvaluator, SearchScore};
use crate::{CardPack, SimulationEvaluationObservation};
use std::cell::RefCell;
use vizier_core::PlayerId;

pub use vizier_search::linear::WEIGHT_SCALE;
pub type LinearModel = vizier_search::linear::LinearModel<TOKEN_SLOTS>;
pub type LinearModelError = vizier_search::linear::LinearModelError<TOKEN_SLOTS>;
pub type WeightBuffer = vizier_search::linear::WeightBuffer<TOKEN_SLOTS>;
const SCORE_SCALE: i64 = 16;
/// Score units one logit is worth in Magic's residual evaluator.
pub const SCORE_PER_LOGIT: i64 = WEIGHT_SCALE * SCORE_SCALE;
const SCORE_LIMIT: i64 = 600_000;

/// A [`SearchEvaluator`] that prices a leaf with fitted weights instead of
/// asserted ones. It sees only the viewer's observation, as every evaluator
/// on this interface does, so it learns the probability of winning given
/// what the actor is allowed to know.
pub struct LinearEvaluator {
    pack: CardPack,
    model: LinearModel,
    families: Selection,
    declared: Option<super::CompositionSummary>,
    pool: super::CompositionSummary,
    scratch: RefCell<Vec<u32>>,
}

impl LinearEvaluator {
    #[must_use]
    pub fn new(pack: CardPack, model: LinearModel) -> Self {
        Self::with_families(pack, model, Selection::all())
    }

    #[must_use]
    pub fn with_families(pack: CardPack, model: LinearModel, families: Selection) -> Self {
        // The pool's shape is what legality alone implies and costs a walk
        // of the whole pack, so it is taken once here rather than at a leaf.
        let pool = super::CompositionSummary::of_pool(&pack);
        Self {
            pack,
            model,
            declared: None,
            pool,
            families,
            scratch: RefCell::new(Vec::with_capacity(256)),
        }
    }

    /// The same evaluator told what the opponent is playing.
    ///
    /// Without it the shape is read from the cards of theirs each position
    /// has shown, falling back on the legal pool. An undisclosed deck is
    /// never unknown.
    #[must_use]
    pub fn against(mut self, declared: super::CompositionSummary) -> Self {
        self.declared = Some(declared);
        self
    }

    /// Use the match's pinned, admitted legal-pool shape for an undisclosed
    /// opponent. Training capture and play must prepare the same summary.
    #[must_use]
    pub fn with_pool(mut self, pool: super::CompositionSummary) -> Self {
        self.pool = pool;
        self
    }

    #[must_use]
    pub const fn model(&self) -> &LinearModel {
        &self.model
    }

    /// The encoder this evaluator reads a position through.
    fn encoder(&self) -> Encoder<'_> {
        let encoder = Encoder::with_families(&self.pack, self.families).with_pool(self.pool);
        match self.declared {
            Some(declared) => encoder.against(declared),
            None => encoder,
        }
    }

    /// The slots this evaluator reads for a position, exactly as it reads
    /// them when it evaluates one.
    ///
    /// A training capture records rows through this rather than building an
    /// encoder of its own, because two constructions of "the same" encoder
    /// drifted once already: the capture told every seat the opponent's list
    /// and play told none, and every trained composition token was one play
    /// never produced. Encoding through the evaluator makes that skew
    /// impossible rather than merely absent.
    #[must_use]
    pub fn slots(
        &self,
        observation: &SimulationEvaluationObservation,
        perspective: PlayerId,
    ) -> Vec<u32> {
        self.encoder().slots(observation, perspective)
    }
}

impl SearchEvaluator<SimulationEvaluationObservation> for LinearEvaluator {
    fn evaluate(
        &self,
        observation: &SimulationEvaluationObservation,
        perspective: PlayerId,
    ) -> SearchScore {
        if let Some(terminal) = &observation.view.terminal {
            return if terminal.winners.is_empty() {
                SearchScore::DRAW
            } else if terminal.winners.contains(&perspective) {
                SearchScore::WIN
            } else {
                SearchScore::LOSS
            };
        }
        let mut scratch = self.scratch.borrow_mut();
        scratch.clear();
        let mut sink = SlotsRef(&mut scratch);
        self.encoder().encode(observation, perspective, &mut sink);
        let raw = self.model.raw(&scratch).saturating_mul(SCORE_SCALE);
        let clamped = raw.clamp(-SCORE_LIMIT, SCORE_LIMIT);
        SearchScore::heuristic(i32::try_from(clamped).unwrap_or(0))
    }
}

/// A sink that writes into a borrowed buffer, so a leaf allocates nothing.
struct SlotsRef<'a>(&'a mut Vec<u32>);

impl super::features::TokenSink for SlotsRef<'_> {
    fn push(&mut self, key: super::features::TokenKey) {
        self.0.push(key.slot());
    }
}

#[cfg(test)]
#[path = "linear_tests.rs"]
mod linear_tests;

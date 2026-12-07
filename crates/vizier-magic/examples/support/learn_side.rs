//! Which evaluator a seat plays, chosen on the command line.
//!
//! The arena compares two of these. Generalizing it from "the learned model
//! against the material one" to "either of these against either of those" is
//! what lets the identity control play its own weights, and what will let a
//! generation play the one before it.

use std::error::Error;

use vizier_core::PlayerId;
use vizier_magic::bot_search::{
    LinearEvaluator, LinearModel, MaterialEvaluator, MaterialWeights, ResidualEvaluator,
    SearchEvaluator, SearchScore,
};
use vizier_magic::{CardPack, SimulationEvaluationObservation};

/// A seat's evaluator, named by a path or by the literal `material`.
#[derive(Clone)]
pub enum Side {
    /// The hand-written theory at whichever weights were read. Boxed because
    /// a weight vector is a few hundred bytes and a linear model is a shared
    /// pointer, and a lopsided enum would carry the difference everywhere.
    Material {
        weights: Box<MaterialWeights>,
        name: String,
    },
    /// The sparse linear model over the token schema.
    Linear { model: LinearModel, name: String },
    /// The theory with a learned correction added to it, written
    /// `BASE+CORRECTION@UNITS`. An unfitted correction plays as the theory
    /// does, which is the floor every from-scratch fit has been measured to
    /// lack.
    ///
    /// `UNITS` is required and not defaulted. It is how many of the theory's
    /// score units one logit of correction is worth, which `train` prints
    /// for the link it fitted; at the linear model's own units the first
    /// correction outweighed its base twenty-nine to one and was a
    /// replacement wearing a residual's name.
    Residual {
        weights: Box<MaterialWeights>,
        model: LinearModel,
        units_per_logit: i64,
        name: String,
    },
}

impl Side {
    /// Resolves a command-line side. `material` is the hand-tuned theory; a
    /// path is read and dispatched on its own header, so a caller never has
    /// to say which kind of weights a file holds.
    ///
    /// # Errors
    /// Reports an unreadable file or one whose header names neither format.
    pub fn parse(spec: &str) -> Result<Self, Box<dyn Error>> {
        if let Some((base, correction)) = spec.split_once('+') {
            // The scale comes from the record `train` wrote beside the
            // weights, unless the spec names one explicitly with `@UNITS`.
            let (correction, units_per_logit) = match correction.rsplit_once('@') {
                Some((correction, units)) => (
                    correction,
                    units
                        .parse()
                        .map_err(|_| format!("{spec}: {units} is not a number of score units"))?,
                ),
                None => (correction, super::base::read_scale(correction, base)?),
            };
            if units_per_logit <= 0 {
                return Err(format!("{spec}: score units have to be positive").into());
            }
            let (
                Self::Material {
                    weights,
                    name: left,
                },
                Self::Linear { model, name: right },
            ) = (Self::parse(base)?, Self::parse(correction)?)
            else {
                return Err(format!(
                    "{spec}: a residual is a material side plus a linear one, in that order"
                )
                .into());
            };
            return Ok(Self::Residual {
                weights,
                model,
                units_per_logit,
                name: format!("{left}+{right}"),
            });
        }
        // The blind control: every position that is not over scores the
        // same, so it plays by terminals alone and has to lose to anything
        // that reads a board. An arena that cannot show that cannot show
        // anything smaller.
        if spec == "blind" {
            return Ok(Self::Linear {
                model: LinearModel::zeros(),
                name: "blind".to_owned(),
            });
        }
        if spec == "material" {
            return Ok(Self::Material {
                weights: Box::new(MaterialWeights::DEFAULT),
                name: "material".to_owned(),
            });
        }
        let text = std::fs::read_to_string(spec).map_err(|error| format!("{spec}: {error}"))?;
        let name = std::path::Path::new(spec).file_stem().map_or_else(
            || spec.to_owned(),
            |stem| stem.to_string_lossy().into_owned(),
        );
        match text.split_whitespace().next() {
            Some("vizier-material-v1") => Ok(Self::Material {
                weights: Box::new(MaterialWeights::from_text(&text)?),
                name,
            }),
            Some("vizier-linear-v2") => Ok(Self::Linear {
                model: LinearModel::from_pinned_text(&text, super::feature_pins())?,
                name,
            }),
            _ => Err(format!("{spec}: neither a material nor a linear weight file").into()),
        }
    }

    #[must_use]
    pub fn name(&self) -> &str {
        match self {
            Self::Material { name, .. }
            | Self::Linear { name, .. }
            | Self::Residual { name, .. } => name,
        }
    }

    /// One evaluator for one worker thread. Each holds its own scratch
    /// buffer, so the arena never shares one across threads.
    #[must_use]
    pub fn evaluator(&self, pack: &CardPack) -> SeatModel {
        match self {
            Self::Material { weights, .. } => {
                SeatModel::Material(MaterialEvaluator::with_weights(pack.clone(), **weights))
            }
            Self::Linear { model, .. } => {
                SeatModel::Linear(LinearEvaluator::new(pack.clone(), model.clone()))
            }
            Self::Residual {
                weights,
                model,
                units_per_logit,
                ..
            } => SeatModel::Residual(Box::new(ResidualEvaluator::new(
                MaterialEvaluator::with_weights(pack.clone(), **weights),
                LinearEvaluator::new(pack.clone(), model.clone()),
                *units_per_logit,
            ))),
        }
    }
}

/// A leaf evaluator of either kind. An enum rather than a trait object,
/// because the search takes its evaluator by generic reference and a sized
/// type keeps that as it is.
pub enum SeatModel {
    Material(MaterialEvaluator),
    Linear(LinearEvaluator),
    /// Boxed: a residual holds both of the others, so leaving it inline
    /// would make every seat pay its size.
    Residual(Box<ResidualEvaluator>),
}

impl SearchEvaluator<SimulationEvaluationObservation> for SeatModel {
    fn evaluate(
        &self,
        observation: &SimulationEvaluationObservation,
        perspective: PlayerId,
    ) -> SearchScore {
        match self {
            Self::Material(evaluator) => evaluator.evaluate(observation, perspective),
            Self::Linear(evaluator) => evaluator.evaluate(observation, perspective),
            Self::Residual(evaluator) => evaluator.evaluate(observation, perspective),
        }
    }

    fn memo_tag(&self) -> Option<vizier_core::Hash256> {
        match self {
            Self::Material(evaluator) => {
                SearchEvaluator::<SimulationEvaluationObservation>::memo_tag(evaluator)
            }
            Self::Linear(_) | Self::Residual(_) => None,
        }
    }
}

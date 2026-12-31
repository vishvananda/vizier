//! Deliberately simple value baseline; rules and action legality live elsewhere.

use vizier_core::PlayerId;

use crate::{CardPack, MagicView, SimulationEvaluationObservation};

use super::material_features::MaterialFeatures;
use super::material_weights::MaterialWeights;
use super::{SearchEvaluator, SearchScore};

/// A replaceable baseline using public board/life and permitted hand counts.
/// It does not parse rendered text or predict rules: a search world reports
/// its permanents through the rules, with each creature's current size, the
/// opposing creatures that may block it and its non-combat keywords, and the
/// evaluator prices those; a bare view without that report is priced by its
/// visible sizes alone. Temporary marked damage alone has no material
/// reward: a speculative ping that neither kills a creature nor enables a
/// later tactic must not look like a permanent gain merely because damage is
/// currently marked on the creature.
///
/// What a position counts is [`MaterialFeatures`]; what each count is worth
/// is [`MaterialWeights`]. The default weights are the numbers this evaluator
/// asserted before the two were separated, so the split changed no value. A
/// weight vector fitted from play replaces them without touching the reading.
pub struct MaterialEvaluator {
    pack: CardPack,
    weights: MaterialWeights,
    memo_tag: std::sync::OnceLock<vizier_core::Hash256>,
}

impl MaterialEvaluator {
    /// The evaluator with the hand-tuned numbers.
    #[must_use]
    pub const fn new(pack: CardPack) -> Self {
        Self {
            pack,
            weights: MaterialWeights::DEFAULT,
            memo_tag: std::sync::OnceLock::new(),
        }
    }

    /// The same reading of a board, priced by fitted numbers.
    #[must_use]
    pub const fn with_weights(pack: CardPack, weights: MaterialWeights) -> Self {
        Self {
            pack,
            weights,
            memo_tag: std::sync::OnceLock::new(),
        }
    }

    #[must_use]
    pub const fn weights(&self) -> &MaterialWeights {
        &self.weights
    }

    /// Evaluates `position` directly from its rules state without constructing
    /// a `MagicView`, matching [`SearchEvaluator::evaluate`] over
    /// [`crate::HypotheticalPosition::observe_for_evaluation`] bit-for-bit.
    #[must_use]
    pub fn evaluate_position(
        &self,
        position: &crate::HypotheticalPosition,
        perspective: PlayerId,
    ) -> SearchScore {
        if let Some(terminal) = position.terminal() {
            return if terminal.winners.is_empty() {
                SearchScore::DRAW
            } else if terminal.winners.contains(&perspective) {
                SearchScore::WIN
            } else {
                SearchScore::LOSS
            };
        }
        let Some(features) = MaterialFeatures::of_engine(position.engine(), perspective) else {
            return self.evaluate(&position.observe_for_evaluation(perspective), perspective);
        };
        let difference = features
            .value(&self.weights)
            .clamp(i64::from(i32::MIN), i64::from(i32::MAX));
        SearchScore::heuristic(i32::try_from(difference).expect("clamped heuristic"))
    }

    fn score(
        &self,
        view: &MagicView,
        perspective: PlayerId,
        features: &MaterialFeatures,
    ) -> SearchScore {
        if let Some(terminal) = &view.terminal {
            return if terminal.winners.is_empty() {
                SearchScore::DRAW
            } else if terminal.winners.contains(&perspective) {
                SearchScore::WIN
            } else {
                SearchScore::LOSS
            };
        }
        let difference = features
            .value(&self.weights)
            .clamp(i64::from(i32::MIN), i64::from(i32::MAX));
        SearchScore::heuristic(i32::try_from(difference).expect("clamped heuristic"))
    }
}

impl SearchEvaluator<MagicView> for MaterialEvaluator {
    fn evaluate(&self, view: &MagicView, perspective: PlayerId) -> SearchScore {
        let features = MaterialFeatures::of_view(&self.pack, view, perspective);
        self.score(view, perspective, &features)
    }
}

impl SearchEvaluator<SimulationEvaluationObservation> for MaterialEvaluator {
    fn evaluate(
        &self,
        observation: &SimulationEvaluationObservation,
        perspective: PlayerId,
    ) -> SearchScore {
        let features = MaterialFeatures::of(&self.pack, observation, perspective);
        self.score(&observation.view, perspective, &features)
    }

    fn memo_tag(&self) -> Option<vizier_core::Hash256> {
        static DEFAULT_MEMO_TAG: std::sync::OnceLock<vizier_core::Hash256> =
            std::sync::OnceLock::new();
        let compute = || {
            let mut hash = vizier_core::CanonicalHasher::new(b"vizier-material-evaluator-v1");
            for weight in self.weights.values() {
                hash.i64(*weight);
            }
            hash.finish()
        };
        if self.weights == MaterialWeights::DEFAULT {
            return Some(*DEFAULT_MEMO_TAG.get_or_init(compute));
        }
        Some(*self.memo_tag.get_or_init(compute))
    }

    fn as_any(&self) -> Option<&dyn std::any::Any> {
        Some(self)
    }
}

/// Evaluates `position` with `evaluator`, using [`MaterialEvaluator`]'s direct
/// rules-state path when applicable and asserting bit-for-bit parity against
/// view projection under [`crate::state::verifying_memos`].
pub(super) fn evaluate_hypothetical<
    E: SearchEvaluator<SimulationEvaluationObservation> + ?Sized,
>(
    position: &crate::HypotheticalPosition,
    evaluator: &E,
    perspective: PlayerId,
) -> SearchScore {
    if let Some(material) = evaluator
        .as_any()
        .and_then(|any| any.downcast_ref::<MaterialEvaluator>())
    {
        let score = material.evaluate_position(position, perspective);
        if crate::state::verifying_memos() {
            let full =
                evaluator.evaluate(&position.observe_for_evaluation(perspective), perspective);
            assert_eq!(
                score, full,
                "direct MaterialEvaluator disagreed with observe_for_evaluation"
            );
        }
        return score;
    }
    evaluator.evaluate(&position.observe_for_evaluation(perspective), perspective)
}

#[cfg(test)]
mod tests {
    use super::super::material_features::{creature_points, life_points};
    use super::MaterialWeights;
    use crate::EvaluationKeywords;
    use crate::{EvaluationCreature, EvaluationKeyword};

    /// The theory's own numbers, which is what these claims are about.
    const THEORY: MaterialWeights = MaterialWeights::DEFAULT;

    fn creature_value(creature: &EvaluationCreature, tapped: bool) -> i64 {
        creature_points(creature, tapped, &THEORY)
    }

    fn life_value(life: i64) -> i64 {
        life_points(life, &THEORY)
    }

    fn bear() -> EvaluationCreature {
        EvaluationCreature {
            power: 2,
            toughness: 2,
            untaps_normally: true,
            blockers: 2,
            opposing_creatures: 2,
            keywords: EvaluationKeywords::default(),
        }
    }

    fn with(keyword: EvaluationKeyword) -> EvaluationCreature {
        EvaluationCreature {
            keywords: [keyword].into_iter().collect(),
            ..bear()
        }
    }

    #[test]
    fn a_trade_beats_the_damage_and_the_last_points_cost_most() {
        // A 2/1 for a 2/2 trade costs less than two life at twenty.
        let lion = EvaluationCreature {
            toughness: 1,
            ..bear()
        };
        let trade = creature_value(&bear(), false) - creature_value(&lion, false);
        assert!(trade < life_value(20) - life_value(18), "{trade}");
        assert!(life_value(6) - life_value(4) > life_value(20) - life_value(18));
        assert!(life_value(2) < life_value(6));
    }

    #[test]
    fn evasion_is_what_the_rules_allow_not_a_keyword() {
        let blocked = creature_value(&bear(), false);
        let one_blocker = creature_value(
            &EvaluationCreature {
                blockers: 1,
                ..bear()
            },
            false,
        );
        let unblockable = creature_value(
            &EvaluationCreature {
                blockers: 0,
                ..bear()
            },
            false,
        );
        assert!(blocked < one_blocker && one_blocker < unblockable);
        assert_eq!(unblockable - blocked, 2 * 30);
        // With no opposing creature at all there is nothing to evade.
        let alone = creature_value(
            &EvaluationCreature {
                blockers: 0,
                opposing_creatures: 0,
                ..bear()
            },
            false,
        );
        assert_eq!(alone, blocked);
    }

    #[test]
    fn combat_keywords_add_and_defender_and_tapping_take_away() {
        let plain = creature_value(&bear(), false);
        assert!(creature_value(&with(EvaluationKeyword::FirstStrike), false) > plain);
        assert!(creature_value(&with(EvaluationKeyword::Trample), false) > plain);
        assert!(creature_value(&with(EvaluationKeyword::Indestructible), false) > plain);
        assert!(creature_value(&with(EvaluationKeyword::Banding), false) > plain);
        assert!(creature_value(&with(EvaluationKeyword::Defender), false) < plain);
        assert_eq!(creature_value(&bear(), true), plain - 10);
    }

    /// The numbers the evaluator used to state in literals, term by term.
    #[test]
    fn the_default_weights_are_the_numbers_the_theory_asserted() {
        assert_eq!(life_value(20), 20 * 40);
        assert_eq!(life_value(4), 4 * 40 - 6 * 6 * 12);
        assert_eq!(creature_value(&bear(), false), 60 + 2 * 45 + 2 * 30);
        let stranded = EvaluationCreature {
            untaps_normally: false,
            ..bear()
        };
        assert_eq!(creature_value(&stranded, true), 60);
    }
}

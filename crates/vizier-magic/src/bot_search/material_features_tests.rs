//! The split into counts and weights changed no value.
//!
//! These tests restate the arithmetic the evaluator used to perform inline,
//! verbatim, and check that counting first and multiplying afterwards gives
//! the same integer. They cover the two places where the reading is not a
//! plain product: the convex cost of the last ten life points, and the
//! evasion share, whose division rounds per creature.

use super::{MaterialFeatures, creature_points, life_points};
use crate::bot_search::material_weights::MaterialWeights;
use crate::{EvaluationCreature, EvaluationKeyword, EvaluationKeywords};

/// The theory as it read before the constants were named.
const THEORY: MaterialWeights = MaterialWeights::DEFAULT;

/// `MaterialEvaluator::creature_value`, copied from the revision before the
/// weights were separated out. This is the reference, not a paraphrase.
fn creature_value_before(creature: &EvaluationCreature, tapped: bool) -> i64 {
    if tapped && !creature.untaps_normally {
        return 60;
    }
    let power = creature.power.clamp(0, 1_000);
    let toughness = creature.toughness.clamp(0, 1_000);
    let mut value = 60 + power * 45 + toughness * 30;
    if creature.opposing_creatures > 0 {
        let unable = i64::from(
            creature.opposing_creatures - creature.blockers.min(creature.opposing_creatures),
        );
        value += power * 30 * unable / i64::from(creature.opposing_creatures);
    }
    let keywords = creature.keywords;
    if keywords.contains(EvaluationKeyword::FirstStrike) {
        value += 30 + power * 15;
    }
    if keywords.contains(EvaluationKeyword::Trample) {
        value += (power - 1).max(0) * 15;
    }
    if keywords.contains(EvaluationKeyword::Indestructible) {
        value += 210;
    }
    if keywords.contains(EvaluationKeyword::Banding) {
        value += 30;
    }
    if keywords.contains(EvaluationKeyword::Defender) {
        value -= power * 27 + 120;
    }
    if tapped {
        value -= 10;
    }
    value
}

/// `MaterialEvaluator::life_value`, likewise copied.
fn life_value_before(life: i64) -> i64 {
    let life = life.clamp(-1_000, 1_000);
    let short = (10 - life).clamp(0, 30);
    life * 40 - short * short * 12
}

/// The keyword set whose members are the bits set in `mask`.
fn keywords(mask: u32) -> EvaluationKeywords {
    EvaluationKeyword::ALL
        .into_iter()
        .enumerate()
        .filter(|(index, _)| mask & (1 << index) != 0)
        .map(|(_, keyword)| keyword)
        .collect()
}

#[test]
fn a_creature_counts_to_exactly_what_it_used_to_be_priced_at() {
    let sizes = [-1_i64, 0, 1, 2, 3, 5, 7, 13];
    let masks = 1 << EvaluationKeyword::ALL.len();
    for power in sizes {
        for toughness in sizes {
            for opposing in 0_u32..=4 {
                for blockers in 0_u32..=5 {
                    for mask in 0..masks {
                        for (tapped, untaps_normally) in
                            [(false, true), (true, true), (true, false), (false, false)]
                        {
                            let creature = EvaluationCreature {
                                power,
                                toughness,
                                untaps_normally,
                                blockers,
                                opposing_creatures: opposing,
                                keywords: keywords(mask),
                            };
                            assert_eq!(
                                creature_points(&creature, tapped, &THEORY),
                                creature_value_before(&creature, tapped),
                                "{power}/{toughness} blockers {blockers} of {opposing} \
                                 keywords {mask:#b} tapped {tapped} untaps {untaps_normally}"
                            );
                        }
                    }
                }
            }
        }
    }
}

#[test]
fn a_life_total_counts_to_exactly_what_it_used_to_be_priced_at() {
    for life in -1_100_i64..=1_100 {
        assert_eq!(
            life_points(life, &THEORY),
            life_value_before(life),
            "{life}"
        );
    }
}

/// The evasion share rounds per creature, so the count carries the rounding
/// and the weight scales the rounded term. A creature that evades a third of
/// three blockers is the case that would disagree if the weight divided.
#[test]
fn the_evasion_share_keeps_its_own_rounding() {
    let creature = EvaluationCreature {
        power: 1,
        toughness: 1,
        untaps_normally: true,
        blockers: 2,
        opposing_creatures: 3,
        keywords: EvaluationKeywords::default(),
    };
    let mut features = MaterialFeatures::ZERO;
    super::creature_features(&creature, false, &mut features);
    assert_eq!(
        features.count(crate::bot_search::MaterialTerm::CreatureEvasion),
        10,
        "one power, one of three unable to block, rounded down from 30/3"
    );
    assert_eq!(
        creature_points(&creature, false, &THEORY),
        creature_value_before(&creature, false)
    );
}

/// Subtraction is what makes a perspective, and it saturates rather than
/// wrapping so an absurd board cannot flip a sign.
#[test]
fn subtracting_a_side_is_term_by_term() {
    use crate::bot_search::MaterialTerm;
    let mut mine = MaterialFeatures::ZERO;
    mine.add(MaterialTerm::Life, 20);
    mine.add(MaterialTerm::CreatureBase, 3);
    let mut theirs = MaterialFeatures::ZERO;
    theirs.add(MaterialTerm::Life, 14);
    theirs.add(MaterialTerm::CreatureBase, 5);
    mine.subtract(&theirs);
    assert_eq!(mine.count(MaterialTerm::Life), 6);
    assert_eq!(mine.count(MaterialTerm::CreatureBase), -2);
    assert_eq!(mine.value(&THEORY), 6 * 40 - 2 * 60);
}

//! Fitting the theory's constants. Play strength is measured by the arena.

use vizier_magic::bot_search::{MaterialTerm, MaterialWeights};

use super::fit;
use crate::corpus::{Row, RowResult};

fn row(game: u32, matchup: u16, life: i32, creatures: i32, result: RowResult) -> Row {
    let mut features = vec![0_i32; MaterialTerm::COUNT];
    features[MaterialTerm::Life.index()] = life;
    features[MaterialTerm::CreatureBase.index()] = creatures;
    Row {
        game,
        matchup,
        turn: 5,
        decision: 0,
        viewer: 1,
        actor: 1,
        result,
        root: None,
        features,
        slots: Vec::new(),
        pair: None,
    }
}

/// A corpus where the side ahead on life wins gives life a positive weight,
/// and a term the corpus never varies keeps none at all. Games alternate
/// inside a matchup, so the held-out split sees both outcomes and the
/// constant predictor is not already right.
#[test]
fn the_fit_follows_the_term_that_decided_the_games() {
    let rows: Vec<Row> = (0..120_u32)
        .map(|game| {
            let ahead = game % 2 == 0;
            row(
                game,
                u16::try_from((game / 2) % 8).unwrap_or(0),
                if ahead { 9 } else { -9 },
                0,
                if ahead {
                    RowResult::Won
                } else {
                    RowResult::Lost
                },
            )
        })
        .collect();
    let fitted = fit(&rows, &[], 400, 4.0);
    assert!(
        fitted.weights.fixed(MaterialTerm::Life) > 0,
        "{:?}",
        fitted.weights.points(MaterialTerm::Life)
    );
    assert_eq!(
        fitted.weights.fixed(MaterialTerm::Indestructible),
        0,
        "a term the corpus never varies has nothing to fit"
    );
    assert!(
        fitted.loss < fitted.baseline_loss,
        "loss {} against base {}",
        fitted.loss,
        fitted.baseline_loss
    );
}

/// A term the corpus says is bad gets a negative weight, however the theory
/// priced it. This is the point of fitting: the numbers can be overturned.
#[test]
fn a_term_the_games_punish_turns_negative() {
    let rows: Vec<Row> = (0..120_u32)
        .map(|game| {
            let many = game % 2 == 0;
            row(
                game,
                u16::try_from((game / 2) % 8).unwrap_or(0),
                0,
                if many { 6 } else { 0 },
                if many {
                    RowResult::Lost
                } else {
                    RowResult::Won
                },
            )
        })
        .collect();
    let fitted = fit(&rows, &[], 400, 4.0);
    assert!(MaterialWeights::DEFAULT.fixed(MaterialTerm::CreatureBase) > 0);
    assert!(
        fitted.weights.fixed(MaterialTerm::CreatureBase) < 0,
        "{}",
        fitted.weights.points(MaterialTerm::CreatureBase)
    );
}

/// An empty corpus leaves the hand-tuned numbers in place rather than
/// producing an evaluator that scores every position at zero.
#[test]
fn nothing_to_fit_keeps_the_asserted_numbers() {
    let fitted = fit(&[], &[], 10, 1.0);
    assert_eq!(fitted.weights, MaterialWeights::DEFAULT);
}

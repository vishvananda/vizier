//! The labelling that stage A turns on: a fitted link and a blend that gives
//! neighbouring positions different targets.

use super::{LogisticLink, spread, targets};
use crate::corpus::{Row, RowResult};
use crate::game::RootValue;

fn row(
    game: u32,
    viewer: u32,
    actor: u32,
    decision: u32,
    result: RowResult,
    score: Option<i32>,
) -> Row {
    Row {
        game,
        // A training matchup: the link is fitted on training rows only, and
        // matchup 0 is the test split.
        matchup: 2,
        turn: u16::try_from(decision).unwrap_or(0),
        decision,
        viewer,
        actor,
        result,
        root: score.map(|score| RootValue {
            score,
            completed_depth: 4,
        }),
        features: Vec::new(),
        slots: Vec::new(),
        pair: None,
    }
}

/// A link fitted on a corpus where a higher score really did win leans the
/// right way and beats the base rate.
#[test]
fn a_fitted_link_follows_the_scores_that_won() {
    let mut rows = Vec::new();
    for game in 0..40_u32 {
        let won = game % 2 == 0;
        let result = if won { RowResult::Won } else { RowResult::Lost };
        let score = if won { 3_000 } else { -3_000 };
        for decision in 0..4 {
            rows.push(row(game, 1, 1, decision, result, Some(score)));
        }
    }
    let link = LogisticLink::fit(&rows, 400, 4.0);
    assert!(link.scale > 0.0, "{link:?}");
    assert!(link.probability(3_000) > 0.5);
    assert!(link.probability(-3_000) < 0.5);
    let (fitted, base) = link.calibration(&rows);
    assert!(fitted < base, "fitted {fitted} against base {base}");
}

/// The other seat's probability is the complement, so one link serves both.
#[test]
fn the_seat_that_is_not_deciding_takes_the_complement() {
    let link = LogisticLink {
        scale: 1.0,
        offset: 0.0,
    };
    let acting = row(0, 1, 1, 0, RowResult::Won, Some(2_000));
    let watching = row(0, 2, 1, 0, RowResult::Lost, Some(2_000));
    let mine = link.row_probability(&acting).expect("value");
    let theirs = link.row_probability(&watching).expect("value");
    assert!((mine + theirs - 1.0).abs() < 1e-6);
    assert!(mine > 0.5);
}

/// The defect stage A fixes, stated as a test: a chain labelled only by the
/// result has one target, and the blend gives every position its own.
#[test]
fn the_blend_gives_neighbouring_positions_different_targets() {
    let link = LogisticLink {
        scale: 1.0,
        offset: 0.0,
    };
    let rows: Vec<Row> = (0..6_u32)
        .map(|decision| {
            #[expect(
                clippy::cast_possible_wrap,
                reason = "a small loop counter scaled into a score"
            )]
            let score = (decision as i32 - 3) * 1_500;
            row(0, 1, 1, decision, RowResult::Won, Some(score))
        })
        .collect();
    let blended = targets(&rows, link, 0.9);
    let flat: Vec<f32> = rows.iter().filter_map(Row::label).collect();
    assert!(spread(&flat) < 1e-6, "the game result alone is one number");
    assert!(spread(&blended) > 0.0, "{blended:?}");
    // The chain's last position keeps the game's own result.
    assert!((blended[5] - 1.0).abs() < 1e-6);
    // Earlier positions are pulled toward what the search saw there, so the
    // one the search scored worst is the one with the lowest target.
    assert!(blended[0] < blended[4], "{blended:?}");
}

/// A search that completed nothing carries the later target back unchanged
/// rather than mixing in a zero, which would read as a certain loss.
#[test]
fn an_absent_value_does_not_pull_a_target_toward_zero() {
    let link = LogisticLink {
        scale: 1.0,
        offset: 0.0,
    };
    let rows = vec![
        row(0, 1, 1, 0, RowResult::Won, None),
        row(0, 1, 1, 1, RowResult::Won, None),
        row(0, 1, 1, 2, RowResult::Won, Some(5_000)),
    ];
    let blended = targets(&rows, link, 0.9);
    assert!((blended[2] - 1.0).abs() < 1e-6);
    assert!((blended[1] - blended[2]).abs() < 1e-6);
    assert!((blended[0] - blended[2]).abs() < 1e-6);
}

/// Chains are per game and per seat: one game's rows never blend into
/// another's, and the two seats' chains stay apart.
#[test]
fn chains_do_not_run_across_games_or_seats() {
    let link = LogisticLink {
        scale: 1.0,
        offset: 0.0,
    };
    let rows = vec![
        row(0, 1, 1, 0, RowResult::Won, Some(4_000)),
        row(0, 2, 1, 0, RowResult::Lost, Some(4_000)),
        row(1, 1, 1, 0, RowResult::Lost, Some(4_000)),
    ];
    let blended = targets(&rows, link, 0.9);
    // Each is the last of its own chain, so each takes its own result.
    assert!((blended[0] - 1.0).abs() < 1e-6);
    assert!((blended[1] - 0.0).abs() < 1e-6);
    assert!((blended[2] - 0.0).abs() < 1e-6);
}

/// Lambda is per decision, not per captured row, so a target's horizon does
/// not depend on the capture stride or on how many decisions were forced in
/// between. Two rows three decisions apart blend as three steps of lambda.
#[test]
fn the_blend_decays_by_decisions_elapsed_not_rows() {
    let link = LogisticLink {
        scale: 1.0,
        offset: 0.0,
    };
    let near = vec![
        row(0, 1, 1, 0, RowResult::Won, Some(0)),
        row(0, 1, 1, 1, RowResult::Won, Some(0)),
    ];
    let far = vec![
        row(0, 1, 1, 0, RowResult::Won, Some(0)),
        row(0, 1, 1, 3, RowResult::Won, Some(0)),
    ];
    let lambda = 0.9_f32;
    let (near, far) = (targets(&near, link, lambda), targets(&far, link, lambda));
    // The last row takes the result; the first mixes it with its own even
    // value by lambda to the power of the gap.
    let expect = |gap: i32| lambda.powi(gap) * 1.0 + (1.0 - lambda.powi(gap)) * 0.5;
    assert!((near[0] - expect(1)).abs() < 1e-5, "{near:?}");
    assert!((far[0] - expect(3)).abs() < 1e-5, "{far:?}");
    assert!(
        far[0] < near[0],
        "further from the result should lean on it less"
    );
}

/// A cut-off game has no result, so its chain ends on its last search value
/// rather than on an outcome, and a row after that last value has no target
/// at all -- marked, not given a draw.
#[test]
fn an_unfinished_game_ends_its_chain_on_the_last_search_value() {
    let link = LogisticLink {
        scale: 1.0,
        offset: 0.0,
    };
    let rows = vec![
        row(0, 1, 1, 0, RowResult::Unknown, Some(0)),
        row(0, 1, 1, 1, RowResult::Unknown, Some(2_000)),
        row(0, 1, 1, 2, RowResult::Unknown, None),
    ];
    let targets = targets(&rows, link, 0.9);
    // The last row has neither a result nor a value.
    assert!(targets[2].is_nan(), "{targets:?}");
    // The one before it ends the chain on its own value.
    let own = link.probability(2_000);
    assert!((targets[1] - own).abs() < 1e-6, "{targets:?}");
    // And the first blends back from there as usual.
    let expect = 0.9_f32.mul_add(own, 0.1 * 0.5);
    assert!((targets[0] - expect).abs() < 1e-5, "{targets:?}");
}

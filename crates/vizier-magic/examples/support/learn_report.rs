//! Paired reporting for the arena.
//!
//! Twenty games a seat gives an interval wider than any difference this
//! program has recorded, so a raw win count is not a result. Every matchup is
//! played twice on one shuffle with the seats exchanged; the pair is the unit
//! of observation, which removes both the deck and the seat from the
//! comparison. Intervals are a paired bootstrap over pairs, following the
//! protocol in the MTG-Causal-RL benchmark paper.

use std::time::Duration;

use super::game::{GameReport, Outcome};
use vizier_core::PlayerId;

/// Resamples deterministically, so a reported interval reproduces.
struct Bootstrap(u64);

impl Bootstrap {
    const fn next(&mut self) -> u64 {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        self.0
    }
}

/// One paired observation: the left evaluator's score over both seats of
/// one shuffle, in `[0, 1]`.
struct Pair {
    matchup: String,
    score: f32,
    decided: bool,
}

#[derive(Default)]
pub struct Tally {
    left: String,
    right: String,
    pairs: Vec<Pair>,
    left_wins: u64,
    right_wins: u64,
    drawn: u64,
    /// Games the clock or the decision budget cut off. These are discarded,
    /// and the share of them is the measurement's own health: stage C asks
    /// for at least four games in five to reach a result.
    unfinished: u64,
    errors: u64,
    left_search: Duration,
    right_search: Duration,
    left_evaluations: u64,
    right_evaluations: u64,
    decisions: u64,
    error_text: Vec<String>,
}

/// The left side's score in one game: one for a win, a half for a game
/// neither side won, zero for a loss. `seat` says which seat it held. A
/// standoff scores a half because both evaluators reached it under the same
/// cap; a game the clock cut off scores nothing, because nobody reached
/// anything.
fn score(report: &GameReport, seat: PlayerId) -> Option<f32> {
    match report.outcome? {
        Outcome::Win(winner) => Some(if winner == seat { 1.0 } else { 0.0 }),
        Outcome::Draw | Outcome::Standoff => Some(0.5),
        Outcome::Unfinished => None,
    }
}

impl Tally {
    /// A tally of `left` against `right`.
    #[must_use]
    pub fn new(left: &str, right: &str) -> Self {
        Self {
            left: left.to_owned(),
            right: right.to_owned(),
            ..Self::default()
        }
    }

    /// Records one pair: the same shuffle with the left evaluator on seat
    /// one, then on seat two.
    pub fn record_pair(
        &mut self,
        first: &str,
        second: &str,
        left_first: &GameReport,
        left_second: &GameReport,
    ) {
        for (report, seat) in [(left_first, PlayerId(1)), (left_second, PlayerId(2))] {
            self.decisions += report.decisions;
            if seat == PlayerId(1) {
                self.left_search += report.search;
                self.left_evaluations += report.evaluations;
            } else {
                self.right_search += report.search;
                self.right_evaluations += report.evaluations;
            }
            if let Some(error) = &report.error {
                self.errors += 1;
                if self.error_text.len() < 8 {
                    // Named by the pairing and seat, so `VIZIER_LEARN_ONLY`
                    // can replay the game that faulted.
                    self.error_text.push(format!(
                        "{first} vs {second}, left on seat {}: {error}",
                        seat.0
                    ));
                }
                continue;
            }
            match score(report, seat) {
                Some(value) if value > 0.75 => self.left_wins += 1,
                Some(value) if value < 0.25 => self.right_wins += 1,
                Some(_) => self.drawn += 1,
                None => self.unfinished += 1,
            }
        }
        let scores: Vec<f32> = [
            score(left_first, PlayerId(1)),
            score(left_second, PlayerId(2)),
        ]
        .into_iter()
        .flatten()
        .collect();
        if scores.is_empty() {
            return;
        }
        #[expect(clippy::cast_precision_loss, reason = "a pair holds at most two games")]
        let count = scores.len() as f32;
        self.pairs.push(Pair {
            matchup: format!("{first} vs {second}"),
            score: scores.iter().sum::<f32>() / count,
            decided: scores.len() == 2,
        });
    }

    fn mean(&self) -> f32 {
        if self.pairs.is_empty() {
            return f32::NAN;
        }
        #[expect(
            clippy::cast_precision_loss,
            reason = "pair counts are far below the f32 integer limit"
        )]
        let count = self.pairs.len() as f32;
        self.pairs.iter().map(|pair| pair.score).sum::<f32>() / count
    }

    /// A percentile bootstrap interval on the mean pair score.
    fn interval(&self) -> (f32, f32) {
        if self.pairs.len() < 2 {
            return (f32::NAN, f32::NAN);
        }
        let mut rng = Bootstrap(0x1234_5678_9abc_def1);
        let mut means = Vec::with_capacity(2_000);
        let size = self.pairs.len();
        for _ in 0..2_000 {
            let mut total = 0.0_f32;
            for _ in 0..size {
                let pick = usize::try_from(rng.next() % size as u64).unwrap_or(0);
                total += self.pairs[pick].score;
            }
            #[expect(
                clippy::cast_precision_loss,
                reason = "pair counts are far below the f32 integer limit"
            )]
            let count = size as f32;
            means.push(total / count);
        }
        means.sort_unstable_by(f32::total_cmp);
        (means[50], means[1_949])
    }

    /// The paired score and its 95% interval.
    #[must_use]
    pub fn summary(&self) -> (f32, f32, f32) {
        let (low, high) = self.interval();
        (self.mean(), low, high)
    }

    /// Pairs that did not split evenly. Between two copies of one evaluator
    /// every pair plays one game twice, seats exchanged, so each splits; one
    /// that does not is the harness favoring a seat or a game that is not
    /// deterministic.
    #[must_use]
    pub fn uneven_pairs(&self) -> usize {
        self.pairs
            .iter()
            .filter(|pair| pair.decided && (pair.score - 0.5).abs() > f32::EPSILON)
            .count()
    }

    /// Pairs with a score, and how many of them completed both games.
    #[must_use]
    pub fn pair_counts(&self) -> (usize, usize) {
        (
            self.pairs.len(),
            self.pairs.iter().filter(|pair| pair.decided).count(),
        )
    }

    /// Prints the full result.
    pub fn report(&self, elapsed: Duration) {
        let games = self.left_wins + self.right_wins + self.drawn + self.unfinished;
        println!("\n== arena: {} against {} ==", self.left, self.right);
        println!(
            "games {games}, pairs {}, errors {}",
            self.pairs.len(),
            self.errors
        );
        println!("  {:14} {}", format!("{} wins", self.left), self.left_wins);
        println!(
            "  {:14} {}",
            format!("{} wins", self.right),
            self.right_wins
        );
        println!("  {:14} {}", "drawn", self.drawn);
        println!("  {:14} {}", "unfinished", self.unfinished);
        self.report_decided(games);
        let (low, high) = self.interval();
        println!(
            "  paired score   {:.3}  95% CI [{low:.3}, {high:.3}]",
            self.mean()
        );
        let verdict = if low > 0.5 {
            format!("{} is ahead", self.left)
        } else if high < 0.5 {
            format!("{} is ahead", self.right)
        } else {
            "no separation at this sample size".to_owned()
        };
        println!("  verdict        {verdict}");
        let complete = self.pairs.iter().filter(|pair| pair.decided).count();
        println!("  complete pairs {complete} of {}", self.pairs.len());
        println!(
            "  search time    {} {:.1}s, {} {:.1}s over {} decisions",
            self.left,
            self.left_search.as_secs_f64(),
            self.right,
            self.right_search.as_secs_f64(),
            self.decisions
        );
        println!(
            "  leaf evals     {} {}, {} {}",
            self.left, self.left_evaluations, self.right, self.right_evaluations
        );
        self.report_matchups();
        for error in &self.error_text {
            println!("  error: {error}");
        }
        println!("elapsed {:.0}s", elapsed.as_secs_f64());
    }

    /// Stage C's gate: a comparison that discards most of its games is weak
    /// whatever it reports, so the share that reached a result is printed
    /// beside the result itself.
    fn report_decided(&self, games: u64) {
        if games == 0 {
            return;
        }
        let decided = games - self.unfinished;
        #[expect(
            clippy::cast_precision_loss,
            reason = "game counts are far below the f64 integer limit"
        )]
        let share = decided as f64 / games as f64;
        let verdict = if share >= 0.8 {
            "decisive"
        } else {
            "too many games discarded to quote a strength difference"
        };
        println!(
            "  decided        {decided} of {games} ({:.0}%), {verdict}",
            share * 100.0
        );
    }

    fn report_matchups(&self) {
        let mut names: Vec<&str> = self
            .pairs
            .iter()
            .map(|pair| pair.matchup.as_str())
            .collect();
        names.sort_unstable();
        names.dedup();
        println!("  per matchup:");
        for name in names {
            let scores: Vec<f32> = self
                .pairs
                .iter()
                .filter(|pair| pair.matchup == name)
                .map(|pair| pair.score)
                .collect();
            if scores.is_empty() {
                continue;
            }
            #[expect(
                clippy::cast_precision_loss,
                reason = "pair counts are far below the f32 integer limit"
            )]
            let count = scores.len() as f32;
            println!(
                "    {:38} {:.2} over {} pairs",
                name,
                scores.iter().sum::<f32>() / count,
                scores.len()
            );
        }
    }
}

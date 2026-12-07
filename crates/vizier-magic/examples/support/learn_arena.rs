//! Two evaluators against each other, and the controls that say whether
//! such a comparison can be believed.
//!
//! Every matchup is played twice on one shuffle with the seats exchanged,
//! so a result is neither a deck nor a seat advantage. Either side is
//! `material`, `blind` or a weight file, optionally followed by settings of
//! its own after `#`: a node budget, so `material#500` searches 500 nodes
//! whatever the other side is given, or `decisions`, so `material#decisions`
//! counts its horizon in decisions rather than game steps.

use std::error::Error;
use std::time::Instant;

use vizier_magic::CardPack;

use super::game::{self, Disclosure, GameConfig, GameReport, SeatEvaluator};
use super::{
    MAX_DECISIONS, clock, decklists, faults, jobs, limits, omniscient, parallel, report, roster,
    side, turn_cap,
};

/// Plays one game, leaving what it faulted on in `VIZIER_LEARN_FAULTS` when
/// that is set, as a capture does.
fn play_recorded<A: SeatEvaluator, B: SeatEvaluator>(
    config: &GameConfig<'_>,
    seats: (&A, &B),
    label: &str,
) -> GameReport {
    let dump = std::env::var("VIZIER_LEARN_FAULTS").ok();
    if dump.is_some() {
        vizier_magic::fault_capture::arm();
    }
    let report = game::play(config, seats.0, seats.1);
    if let Some(directory) = dump {
        let captured = vizier_magic::fault_capture::take();
        let raised = vizier_magic::fault_capture::notes();
        vizier_magic::fault_capture::disarm();
        if report.error.is_some() {
            let written = faults::write(&directory, label, captured.as_ref(), &raised);
            println!("  {label}: {written}");
        }
    }
    report
}

/// A side as named on the command line, with the node budget it was given.
pub struct Budgeted {
    side: side::Side,
    nodes: Option<u64>,
    step_horizon: bool,
    search: super::game::SeatSearch,
    name: String,
}

impl Budgeted {
    /// Resolves `SPEC` followed by any of `#NODES`, `#steps` (a step horizon),
    /// `#settled` (edges ordered once their stacks resolve), `#qN` (the
    /// first `N` quiet moves past the horizon, all of them for `#q0`),
    /// `#dN` (a depth cap of `N`), `#unscheduled` (a leaf scored before an
    /// event scheduled this turn fires), `#unpruned` (every target of every
    /// ability tried), `#unforced` (a node for every pass past the
    /// horizon), `#msN` (a deadline of `N` ms a search), `#awN` (up to `N`
    /// worlds when the first finishes early), `#nullN` (a null world beside
    /// them at `N`%, 20 by default) and `#mcts` (MCTS in place of alpha-beta).
    ///
    /// # Errors
    /// Reports a side that does not resolve or a setting that is neither.
    pub fn parse(spec: &str) -> Result<Self, Box<dyn Error>> {
        let mut parts = spec.split('#');
        let side = side::Side::parse(parts.next().unwrap_or(spec))?;
        let mut nodes = None;
        let mut step_horizon = false;
        let mut search = super::game::SeatSearch::default();
        let mut name = side.name().to_owned();
        for setting in parts {
            if setting == "steps" {
                step_horizon = true;
            } else if setting == "settled" {
                search.settled_order = true;
            } else if setting == "unscheduled" {
                search.scheduled_completion = Some(false);
            } else if setting == "unpruned" {
                search.target_pruning = Some(false);
            } else if let Some(share) = setting.strip_prefix("null") {
                search.null_world = Some(if share.is_empty() {
                    0.2
                } else {
                    share
                        .parse::<f64>()
                        .map_err(|_| format!("{spec}: {setting} is not a null share"))?
                        / 100.0
                });
            } else if setting == "unforced" {
                search.forced_continuations = Some(false);
            } else if let Some(worlds) = setting.strip_prefix("aw") {
                search.adaptive_worlds = Some(
                    worlds
                        .parse()
                        .map_err(|_| format!("{spec}: {setting} is not a world count"))?,
                );
            } else if let Some(ms) = setting.strip_prefix("ms") {
                search.deadline_ms = Some(
                    ms.parse()
                        .map_err(|_| format!("{spec}: {setting} is not a deadline"))?,
                );
            } else if setting == "mcts" {
                search.mcts = Some(true);
            } else if let Some(depth) = setting.strip_prefix('d') {
                search.max_depth = Some(
                    depth
                        .parse()
                        .map_err(|_| format!("{spec}: {setting} is not a depth"))?,
                );
            } else if let Some(width) = setting.strip_prefix('q') {
                let width: usize = width
                    .parse()
                    .map_err(|_| format!("{spec}: {setting} is not a quiet width"))?;
                search.quiet_width = if width == 0 {
                    vizier_magic::bot_search::QuietWidth::All
                } else {
                    vizier_magic::bot_search::QuietWidth::First(width)
                };
            } else {
                nodes = Some(setting.parse().map_err(|_| {
                    format!("{spec}: {setting} is neither a node budget, `steps` nor `settled`")
                })?);
            }
            name.push('#');
            name.push_str(setting);
        }
        Ok(Self {
            side,
            nodes,
            step_horizon,
            search,
            name,
        })
    }
}

/// Plays each comparison over the roster, `pairs` shuffles a matchup, all
/// of their games in one pool so the slowest game of one comparison does not
/// hold the others' threads idle, and returns a tally for each.
pub fn play_many(
    pack: &CardPack,
    comparisons: &[(&Budgeted, &Budgeted)],
    pairs: u64,
    nodes: u64,
    depth: u16,
) -> Result<(Vec<report::Tally>, std::time::Duration), Box<dyn Error>> {
    let list = jobs(roster()?, pairs);
    for (left, right) in comparisons {
        println!(
            "{} vs {}: {} pairs, {} games, {nodes} nodes a search, depth {depth}",
            left.name,
            right.name,
            list.len(),
            list.len() * 2
        );
    }
    let work: Vec<(usize, usize)> = (0..comparisons.len())
        .flat_map(|comparison| (0..list.len()).map(move |job| (comparison, job)))
        .collect();
    let started = Instant::now();
    let played = parallel::map(
        &work,
        parallel::threads(),
        || {
            comparisons
                .iter()
                .map(|(left, right)| (left.side.evaluator(pack), right.side.evaluator(pack)))
                .collect::<Vec<_>>()
        },
        |evaluators, _, &(comparison, job)| {
            let job = &list[job];
            let (left, right) = comparisons[comparison];
            let (first, second) = &evaluators[comparison];
            let Ok(decks) = decklists(pack, job.first, job.second) else {
                return None;
            };
            let config = |seat_nodes, (seat_step_horizon, seat_search)| GameConfig {
                pack,
                decks: &decks,
                seed: job.seed,
                max_decisions: MAX_DECISIONS,
                worlds: 1,
                limits: limits(nodes, depth),
                seat_nodes,
                seat_step_horizon,
                seat_search,
                capture: false,
                capture_stride: 1,
                disclose: Disclosure::Undisclosed,
                max_turns: turn_cap(),
                max_seconds: clock(),
                trace: false,
                omniscient: omniscient(),
            };
            // One shuffle, the left evaluator on each seat in turn, each
            // side keeping its own budget whichever seat it holds.
            let label = format!("{}-{}-{}", job.first.name, job.second.name, job.seed);
            let one = play_recorded(
                &config(
                    [left.nodes, right.nodes],
                    (
                        [left.step_horizon, right.step_horizon],
                        [left.search, right.search],
                    ),
                ),
                (first, second),
                &format!("{label}-left-first"),
            );
            let two = play_recorded(
                &config(
                    [right.nodes, left.nodes],
                    (
                        [right.step_horizon, left.step_horizon],
                        [right.search, left.search],
                    ),
                ),
                (second, first),
                &format!("{label}-left-second"),
            );
            Some((one, two))
        },
    );
    let mut tallies: Vec<report::Tally> = comparisons
        .iter()
        .map(|(left, right)| report::Tally::new(&left.name, &right.name))
        .collect();
    for (&(comparison, job), outcome) in work.iter().zip(played) {
        let Some((one, two)) = outcome else { continue };
        let job = &list[job];
        tallies[comparison].record_pair(job.first.name, job.second.name, &one, &two);
    }
    Ok((tallies, started.elapsed()))
}

/// The `arena` mode: one comparison, reported in full.
///
/// # Errors
/// Reports a side that does not resolve or a roster that does not.
pub fn run(
    pack: &CardPack,
    sides: (&str, &str),
    pairs: u64,
    nodes: u64,
    depth: u16,
) -> Result<(), Box<dyn Error>> {
    let left = Budgeted::parse(sides.0)?;
    let right = Budgeted::parse(sides.1)?;
    let (tallies, elapsed) = play_many(pack, &[(&left, &right)], pairs, nodes, depth)?;
    for tally in &tallies {
        tally.report(elapsed);
    }
    Ok(())
}

/// One control's verdict, for the summary at the end.
struct Verdict {
    name: String,
    passed: bool,
    detail: String,
}

/// The `controls` mode: whether the arena can measure anything at all.
///
/// A learned evaluator that looked sound offline has lost every game of an
/// arena before, and an arena that cannot tell its own seats apart, or a
/// blind player from a sighted one, or a large budget from a small one,
/// would report a difference that is not there as readily as one that is.
/// Three controls, each with a known answer:
///
/// - **Mirror.** Material against itself. Play is deterministic under a node
///   budget, so each pair is one game played twice with the seats exchanged
///   and must split exactly; every uneven pair is a harness fault.
/// - **Blind.** A side that scores every unfinished position the same
///   against material. It has to lose, with an interval clear of a half.
/// - **Ladder.** Material at a quarter, half and twice the budget against
///   material at the budget. The score has to rise with the budget; if it
///   does not, the search is not what decides these games, and nothing an
///   evaluator changes will show.
///
/// # Errors
/// Reports a roster that does not resolve.
pub fn controls(pack: &CardPack, pairs: u64, nodes: u64, depth: u16) -> Result<(), Box<dyn Error>> {
    let material = Budgeted::parse("material")?;
    let blind = Budgeted::parse("blind")?;
    let reference = Budgeted::parse(&format!("material#{nodes}"))?;
    let budgets = [nodes / 4, nodes / 2, nodes * 2];
    let rungs = budgets
        .iter()
        .map(|budget| Budgeted::parse(&format!("material#{}", budget.max(&1))))
        .collect::<Result<Vec<_>, _>>()?;
    let mut comparisons = vec![(&material, &material), (&blind, &material)];
    comparisons.extend(rungs.iter().map(|rung| (rung, &reference)));
    let (tallies, elapsed) = play_many(pack, &comparisons, pairs, nodes, depth)?;
    for tally in &tallies {
        tally.report(elapsed);
    }
    let mut verdicts = Vec::new();

    let mirror = &tallies[0];
    let uneven = mirror.uneven_pairs();
    let (scored, complete) = mirror.pair_counts();
    verdicts.push(Verdict {
        name: "mirror".to_owned(),
        passed: uneven == 0 && complete > 0,
        detail: format!("{uneven} uneven of {complete} complete pairs ({scored} scored)"),
    });

    let (mean, low, high) = tallies[1].summary();
    verdicts.push(Verdict {
        name: "blind".to_owned(),
        passed: high < 0.5,
        detail: format!("blind scores {mean:.3} [{low:.3}, {high:.3}]"),
    });

    let ladder: Vec<(u64, (f32, f32, f32))> = budgets
        .iter()
        .zip(&tallies[2..])
        .map(|(budget, tally)| (*budget, tally.summary()))
        .collect();
    let rising = ladder.windows(2).all(|pair| pair[0].1.0 < pair[1].1.0);
    verdicts.push(Verdict {
        name: "ladder".to_owned(),
        passed: rising,
        detail: ladder
            .iter()
            .map(|(budget, (mean, low, high))| {
                format!("{budget} nodes {mean:.3} [{low:.3}, {high:.3}]")
            })
            .collect::<Vec<_>>()
            .join(", "),
    });

    println!("\n== controls, {pairs} pairs a matchup at {nodes} nodes ==");
    for verdict in &verdicts {
        println!(
            "  {:8} {}  {}",
            verdict.name,
            if verdict.passed { "PASS" } else { "FAIL" },
            verdict.detail
        );
    }
    Ok(())
}

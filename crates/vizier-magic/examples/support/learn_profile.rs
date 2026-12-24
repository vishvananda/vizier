//! Where a real game's search time goes.
//!
//! The node bench profiles six small boards from the Revised puzzles, and
//! the capture spends its time on Shandalar boards, which are larger, wider
//! and dearer: 788 ms a searched decision against the bench's few hundred
//! microseconds a node. An optimisation chosen on the bench boards is chosen
//! on the wrong workload. This plays one real game with the engine's span
//! profiler armed and reports self time per searched decision.
//!
//! Needs the `runtime-profiling` feature; without it the spans compile to
//! nothing and there is nothing to report.

use std::error::Error;
#[cfg(feature = "runtime-profiling")]
use std::time::Instant;

use vizier_magic::CardPack;
#[cfg(feature = "runtime-profiling")]
use vizier_magic::bot_search::MaterialEvaluator;

#[cfg(feature = "runtime-profiling")]
use super::game;
use super::game::GameConfig;

#[cfg(feature = "runtime-profiling")]
#[expect(
    clippy::unnecessary_wraps,
    reason = "shares the signature of the build without profiling, which reports the missing feature"
)]
pub fn run(pack: &CardPack, config: &GameConfig<'_>) -> Result<(), Box<dyn Error>> {
    let evaluator = MaterialEvaluator::new(pack.clone());
    vizier_magic::state::profile::bench::begin();
    vizier_magic::state::search_profile::begin();
    let started = Instant::now();
    let report = game::play(config, &evaluator, &evaluator);
    let wall = started.elapsed();
    let nodes = vizier_magic::state::search_profile::finish();
    let spans = vizier_magic::state::profile::bench::spans();
    let _ = vizier_magic::state::profile::bench::finish();
    let searched = report.decisions.saturating_sub(report.forced).max(1);
    if std::env::var_os("VIZIER_CARRY_WORLDS").is_some() {
        println!(
            "worlds carried to a seat's next search: {}",
            report.worlds_reused
        );
    }
    println!(
        "{:?} at turn {} after {} decisions, {} searched, {:.1}s wall, {:.1}s searching, {} evaluations",
        report.outcome,
        report.turns,
        report.decisions,
        searched,
        wall.as_secs_f64(),
        report.search.as_secs_f64(),
        report.evaluations
    );
    #[expect(
        clippy::cast_precision_loss,
        reason = "decision counts are far below the f64 integer limit"
    )]
    let per = searched as f64;
    let total_self: u64 = spans.iter().map(|span| span.4).sum();
    println!("\nspans by self time, per searched decision:");
    let mut spans = spans;
    spans.sort_by_key(|span| std::cmp::Reverse(span.4));
    for (name, nanos, count, lookups, self_nanos) in spans.into_iter().take(200) {
        #[expect(
            clippy::cast_precision_loss,
            reason = "nanosecond totals are far below the f64 integer limit for a game"
        )]
        let (self_ms, total_ms, share, entries, lookups) = (
            self_nanos as f64 / 1e6 / per,
            nanos as f64 / 1e6 / per,
            self_nanos as f64 * 100.0 / total_self.max(1) as f64,
            count as f64 / per,
            lookups as f64 / per,
        );
        println!(
            "  {name:32} self {self_ms:8.2} ms  ({share:4.1}%)  of {total_ms:8.2} ms  \
             {entries:9.1} entries  {lookups:9.1} lookups"
        );
    }
    node_report(&nodes);
    Ok(())
}

/// Where a visited node's time and work go, by what the search was doing:
/// the table Step 0 of `design/bot-node-throughput.md` asks for.
#[cfg(feature = "runtime-profiling")]
#[expect(
    clippy::cast_precision_loss,
    reason = "counts and nanoseconds are far below the f64 integer limit"
)]
pub fn node_report(profile: &vizier_magic::state::search_profile::SearchProfile) {
    let nodes = profile.total("node").max(1) as f64;
    let searching: u64 = profile
        .nanos
        .iter()
        .filter(|(activity, _)| *activity != vizier_magic::state::search_profile::OUTSIDE)
        .map(|(_, nanos)| nanos)
        .sum();
    println!(
        "\nper visited node: {:.0} nodes, {:.1} µs a node inside the search",
        nodes,
        searching as f64 / 1e3 / nodes
    );
    println!(
        "  {:10} {:>9} {:>6} {:>12} {:>12} {:>8}",
        "activity", "µs", "share", "transitions", "projections", "keys"
    );
    let mut activities = profile.nanos.clone();
    activities.sort_by_key(|(_, nanos)| std::cmp::Reverse(*nanos));
    for (activity, nanos) in activities {
        if activity == vizier_magic::state::search_profile::OUTSIDE {
            continue;
        }
        println!(
            "  {activity:10} {:9.1} {:5.1}% {:12.2} {:12.2} {:8.2}",
            nanos as f64 / 1e3 / nodes,
            nanos as f64 * 100.0 / searching.max(1) as f64,
            profile.count(activity, "transition") as f64 / nodes,
            profile.count(activity, "projection") as f64 / nodes,
            profile.count(activity, "key") as f64 / nodes,
        );
    }
    let outside = profile.count(vizier_magic::state::search_profile::OUTSIDE, "transition");
    let per = |event: &str| profile.total(event) as f64 / nodes;
    let share = |part: &str, whole: &str| {
        profile.total(part) as f64 * 100.0 / profile.total(whole).max(1) as f64
    };
    println!(
        "  (outside the search: {outside} transitions, {} projections)",
        profile.count(vizier_magic::state::search_profile::OUTSIDE, "projection")
    );
    println!(
        "  enumerations {:.2} a node, {:.1}% repeated in the same search, {:.1}% repeated in the game",
        per("enumeration"),
        share("enumeration repeated in search", "enumeration"),
        share("enumeration repeated in game", "enumeration")
    );
    println!(
        "  edges {:.2} a node, executed at enumeration {:.2}, never taken {:.2} ({:.1}% of executed, {:.2} steps a node)",
        per("edge"),
        per("built edge"),
        per("built edge never taken"),
        share("built edge never taken", "built edge"),
        per("steps of built edges never taken")
    );
    println!(
        "  expansions {:.2} a node, {:.1}% from an executed edge, {:.1}% repeated in the same search, \
         {:.1}% repeated in the game; evaluations {:.2} a node",
        per("expand"),
        share("expand from built edge", "expand"),
        share("expand repeated in search", "expand"),
        share("expand repeated in game", "expand"),
        per("evaluation")
    );
    println!(
        "  table keys {:.2} a node, {:.1}% repeated in the same search, {:.1}% repeated in the game",
        per("key") - profile.count("enumerate", "key") as f64 / nodes,
        share("table key repeated in search", "key"),
        share("table key repeated in game", "key"),
    );
    println!(
        "  positions without identity: {:.1}% repeated in the same search, {:.1}% repeated in the game",
        share("proof key repeated in search", "proof key"),
        share("proof key repeated in game", "proof key"),
    );
    println!(
        "  settles {:.2} a node, memo hits {:.2} a node",
        per("settle"),
        per("settle memo hit")
    );
    println!(
        "  positions left unbuilt {:.2} a node, built later {:.2}; facts read back {:.2}, actions read back {:.2}",
        per("position left unbuilt"),
        per("position built later"),
        per("fact read back"),
        per("actions read back")
    );
}

#[cfg(not(feature = "runtime-profiling"))]
pub fn run(_pack: &CardPack, _config: &GameConfig<'_>) -> Result<(), Box<dyn Error>> {
    Err("profile needs `--features runtime-profiling`".into())
}

/// The `profile-position` mode: one search from a saved position, the way
/// the game would have run it, repeated so its time is not one sample.
///
/// A real game's profile moves whenever play does, so a change that alters
/// a single decision profiles a different game. A saved position does not
/// move: every step of the throughput plan is measured on the same ones.
/// Each repetition starts with an empty settled memo, as the first search
/// of a game does; a game's later searches find much of theirs there.
///
/// Without the `runtime-profiling` feature it reports the time alone, which
/// is the number to compare: the spans cost time of their own.
///
/// The search limits every mode builds: `nodes` and `depth`, with the
/// rules work and table the harness always gives a search.
#[must_use]
pub fn limits(nodes: u64, depth: u16) -> vizier_magic::bot_search::SearchLimits {
    vizier_magic::bot_search::SearchLimits {
        max_depth: depth,
        max_nodes: nodes,
        max_rules_work: 8_000_000,
        work_per_transition: 100_000,
        actions_per_node: 256,
        table_entries: 1 << 14,
        deadline: None,
    }
}

/// The engine a kept position file holds: a checkpoint, which resumes a
/// suspended decision, or a hard position's state snapshot.
///
/// # Errors
/// Reports a file that does not read or decode.
pub fn load(pack: &CardPack, path: &str) -> Result<vizier_magic::MagicEngine, Box<dyn Error>> {
    use std::collections::BTreeMap;
    // A failed decision is kept as a checkpoint, which resumes a suspended
    // decision; a hard position as a state snapshot.
    Ok(if path.ends_with(".checkpoint.pb") {
        vizier_magic_wire::decode_checkpoint_bytes(&std::fs::read(path)?, pack.clone())
            .map_err(|error| format!("{error:?}"))?
    } else {
        let state = vizier_magic_wire::decode_snapshot_bytes(&std::fs::read(path)?, pack)
            .map_err(|error| format!("{error:?}"))?;
        vizier_magic::MagicEngine::from_serialization_record(
            pack.clone(),
            vizier_magic::MagicEngineRecord {
                initial_state: state.clone(),
                journal_base_state: None,
                state,
                idempotency: BTreeMap::new(),
                batches: Vec::new(),
                had_committed_batch: false,
                last_priority_grant_cause: vizier_magic::PriorityGrantCause::TurnBoundary,
                in_flight: None,
                boundary_work: None,
                work_budget: vizier_magic::DEFAULT_WORK_BUDGET,
            },
        )
        .map_err(|error| format!("{error:?}"))?
    })
}

/// The cardpack a run plays with: the supported playtest pack, unless
/// `VIZIER_LEARN_PACK` names another, so a position kept from another
/// match's cardpack (an adventure diagnostic's, say) can be searched again.
///
/// # Errors
/// Reports a pack that does not read or decode.
pub fn pack() -> Result<CardPack, Box<dyn Error>> {
    Ok(match std::env::var_os("VIZIER_LEARN_PACK") {
        Some(path) => CardPack::load(std::path::Path::new(&path), None)?,
        None => CardPack::supported_playtest()?,
    })
}

/// # Errors
/// Reports a snapshot that does not decode or a search that fails.
pub fn position(
    pack: &CardPack,
    path: &str,
    limits: vizier_magic::bot_search::SearchLimits,
    repeats: u32,
    decision_horizon: bool,
) -> Result<(), Box<dyn Error>> {
    use std::collections::BTreeMap;
    // `VIZIER_POSITION_DEPTH` lifts the browser's depth cap, to measure how
    // far a budget would reach without it.
    let limits = vizier_magic::bot_search::SearchLimits {
        max_depth: std::env::var("VIZIER_POSITION_DEPTH")
            .ok()
            .and_then(|depth| depth.parse().ok())
            .unwrap_or(limits.max_depth),
        ..limits
    };
    let engine = load(pack, path)?;
    let _fault = FaultReport::arm(path);
    let actor = engine.semantic_actor();
    // A game exports and decodes both players' views at every decision,
    // forced or not; a view the harness refused is refused here too.
    if std::env::var_os("VIZIER_POSITION_VIEW").is_some() {
        for player in [vizier_core::PlayerId(1), vizier_core::PlayerId(2)] {
            let projection = vizier_magic::ViewerProjection::for_player_view(player, 1);
            match super::game::capture_view(&engine, pack, player, projection) {
                Ok(_) => println!("view {}: exported", player.0),
                Err(error) => println!("view {}: {error}", player.0),
            }
        }
    }
    let evaluator = vizier_magic::bot_search::MaterialEvaluator::new(pack.clone());
    {
        use vizier_magic::bot_search::SearchPosition;
        let root = engine.omniscient_search_root();
        let actions = root
            .legal_actions(limits.actions_per_node)
            .map_err(|error| format!("{error:?}"))?;
        let mut kinds = BTreeMap::<String, usize>::new();
        for decision in &actions.actions {
            let kind = decision
                .steps
                .iter()
                .map(|step| {
                    let text = format!("{:?}", step.kind);
                    text.split(['(', ' ', '{']).next().unwrap_or("?").to_owned()
                })
                .collect::<Vec<_>>()
                .join("+");
            *kinds.entry(kind).or_default() += 1;
        }
        println!(
            "root: {} decisions (complete {}), {kinds:?}",
            actions.actions.len(),
            actions.complete
        );
    }
    let mut best = std::time::Duration::MAX;
    let mut last = None;
    for repeat in 0..repeats.max(1) {
        let root = engine.omniscient_search_root();
        let root = if std::env::var_os("VIZIER_POSITION_SETTLED").is_none() {
            root.with_quick_order()
        } else {
            root
        };
        let root = if decision_horizon {
            root.with_decision_horizon()
        } else {
            root
        };
        let profiled = cfg!(feature = "runtime-profiling") && repeat + 1 == repeats.max(1);
        if profiled {
            #[cfg(feature = "runtime-profiling")]
            vizier_magic::state::profile::bench::begin();
            vizier_magic::state::search_profile::begin();
        }
        // `VIZIER_POSITION_MS` gives the search a deadline, as a browser's
        // search has, to compare searches at equal time.
        let limits = vizier_magic::bot_search::SearchLimits {
            deadline: std::env::var("VIZIER_POSITION_MS")
                .ok()
                .and_then(|ms| ms.parse().ok())
                .map(vizier_magic::bot_search::Deadline::after_ms),
            ..limits
        };
        let started = std::time::Instant::now();
        // `VIZIER_POSITION_VIEW` searches the same position from the actor's
        // player view instead, one world dealt the real hidden cards.
        let report = if std::env::var_os("VIZIER_POSITION_VIEW").is_some() {
            let belief = super::worlds::search_view_truth(
                &engine,
                pack,
                actor,
                &evaluator,
                (limits, decision_horizon),
            )?;
            println!("worlds {}", belief.samples);
            vizier_magic::bot_search::SearchReport {
                action: belief.action,
                score: None,
                completed_depth: belief.completed_depth,
                interrupted: belief.interrupted,
                truncated_actions: belief.truncated_actions,
                no_progress: belief.no_progress,
                root_values: Vec::new(),
                partial_action: None,
                stats: belief.stats,
            }
        } else {
            vizier_magic::bot_search::minimax(&root, &evaluator, actor, limits)
                .map_err(|error| format!("{error}"))?
        };
        best = best.min(started.elapsed());
        drop(root);
        let nodes = vizier_magic::state::search_profile::finish();
        let spans = profiled.then(profile_spans).unwrap_or_default();
        last = Some((report, nodes, spans));
    }
    let Some((report, nodes, mut spans)) = last else {
        return Ok(());
    };
    #[expect(
        clippy::cast_precision_loss,
        reason = "node counts are far below the f64 integer limit"
    )]
    let per_node = best.as_secs_f64() * 1e6 / report.stats.nodes.max(1) as f64;
    println!(
        "{path}: {} nodes, depth {}, {} evaluations, best of {repeats} {:.1} ms, {per_node:.1} µs a node",
        report.stats.nodes,
        report.completed_depth,
        report.stats.evaluations,
        best.as_secs_f64() * 1e3,
    );
    println!(
        "decision {:?}",
        report.action.map(|decision| decision.steps)
    );
    // `VIZIER_EDGE_CENSUS`: the nodes each kind of decision reached.
    for (label, count) in vizier_magic::bot_search::take_edge_census() {
        println!("census\t{count}\t{label}");
    }
    if spans.is_empty() {
        return Ok(());
    }
    node_report(&nodes);
    spans.sort_by_key(|span| std::cmp::Reverse(span.4));
    println!("\nspans by self time, µs a node:");
    #[expect(
        clippy::cast_precision_loss,
        reason = "nanosecond totals are far below the f64 integer limit"
    )]
    let nodes = report.stats.nodes.max(1) as f64;
    for (name, _, count, _, self_nanos) in spans.into_iter().take(25) {
        #[expect(
            clippy::cast_precision_loss,
            reason = "nanosecond totals are far below the f64 integer limit"
        )]
        let (micros, entries) = (self_nanos as f64 / 1e3 / nodes, count as f64 / nodes);
        println!("  {name:32} {micros:8.1} µs  {entries:7.2} entries");
    }
    Ok(())
}

/// The spans of the session ending, which is then ended.
#[cfg(feature = "runtime-profiling")]
fn profile_spans() -> Vec<(&'static str, u64, u64, u64, u64)> {
    let spans = vizier_magic::state::profile::bench::spans();
    let _ = vizier_magic::state::profile::bench::finish();
    spans
}

#[cfg(not(feature = "runtime-profiling"))]
fn profile_spans() -> Vec<(&'static str, u64, u64, u64, u64)> {
    Vec::new()
}

#[cfg(not(feature = "runtime-profiling"))]
pub fn node_report(_profile: &vizier_magic::state::search_profile::SearchProfile) {}

/// Under `VIZIER_POSITION_FAULT`, reports the first engine fault a replay
/// raised when the replay ends, however it ends: where it was raised, on
/// what, by which command, and the state -- a sampled world's, for a
/// search from a view -- the command was submitted against, written next
/// to the replayed position.
struct FaultReport(Option<std::path::PathBuf>);

impl FaultReport {
    fn arm(path: &str) -> Self {
        let armed = std::env::var_os("VIZIER_POSITION_FAULT").is_some();
        if armed {
            vizier_magic::fault_capture::arm();
        }
        Self(armed.then(|| std::path::PathBuf::from(path)))
    }
}

impl Drop for FaultReport {
    fn drop(&mut self) {
        let Some(path) = &self.0 else {
            return;
        };
        if let Some(fault) = vizier_magic::fault_capture::take() {
            println!("fault: {:?}", fault.fault);
            println!("site: {}", fault.site.as_deref().unwrap_or("?"));
            println!("subject: {}", fault.subject.as_deref().unwrap_or("?"));
            println!("player: {}", fault.player.0);
            println!("command: {}", fault.command);
            let written = path.with_extension("fault.state.pb");
            if std::fs::write(
                &written,
                vizier_magic_wire::encode_snapshot_bytes(&fault.state),
            )
            .is_ok()
            {
                println!("faulting state: {}", written.display());
            }
        } else {
            let notes = vizier_magic::fault_capture::notes();
            if notes.site.is_some() || notes.subject.is_some() {
                println!("site: {}", notes.site.as_deref().unwrap_or("?"));
                println!("subject: {}", notes.subject.as_deref().unwrap_or("?"));
            }
        }
        vizier_magic::fault_capture::disarm();
    }
}

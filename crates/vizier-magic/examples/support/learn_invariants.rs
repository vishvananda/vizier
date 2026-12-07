//! Properties any leaf value should have, checked on positions real games
//! reach.
//!
//! A linear evaluator fitted elsewhere on board features looked sound
//! offline -- held-out loss better than its training loss -- and lost every
//! game of its arena, because it had learned the habits of the player that
//! generated its data: lands counted against it, cards held in hand for it,
//! so it stopped developing its board. Holding a model to properties that
//! follow from the game itself catches that before an arena has to.
//!
//! Each check compares one evaluator's value of a position with its value of
//! the same position changed in a way whose sign is known:
//!
//! - **More life** for the actor never lowers the actor's value, and **less
//!   life** for the opponent never does either.
//! - **A land drop** should rarely lower it: the position after playing a
//!   land is compared with the position before, at the same step with the
//!   same player to act, through the real transition rather than an edited
//!   view. Reported rather than required: holding a land is sometimes right
//!   -- discard fodder, a hand kept above what The Rack punishes, an
//!   opponent kept guessing -- and two prices for a held land that never
//!   broke this both lost to the hand-written theory that breaks it one time
//!   in seven. A model that breaks it most of the time, as the refit that
//!   lost four games in five did, is still worth distrusting.
//! - **Perspective.** The same position read by the other player should not
//!   be good for both. A linear model is not built antisymmetric, so this is
//!   reported, not required.
//!
//! Positions come from games a cheap depth-one search plays, since only the
//! positions matter, and every side named is checked on the same ones.

use std::error::Error;
use std::time::Instant;

use vizier_core::PlayerId;
use vizier_magic::bot_search::{SearchEvaluator, SearchPosition, SearchTransition};
use vizier_magic::{CardPack, SimulationActionKind, SimulationEvaluationObservation};

use super::game::{Disclosure, GameConfig, SeatEvaluator, setup};
use super::side::SeatModel;
use super::{
    HARVEST_NODES, MAX_DECISIONS, clock, decklists, discriminate, jobs, limits, omniscient,
    parallel, roster, side, turn_cap,
};

/// Rules work one land drop may take while it is played.
const EDGE_WORK: u32 = 100_000;
/// How much life a check adds or takes.
const LIFE: i64 = 3;

/// How often one property held.
#[derive(Debug, Default, Clone, Copy)]
struct Check {
    checked: u64,
    broken: u64,
}

impl Check {
    fn record(&mut self, held: bool) {
        self.checked += 1;
        self.broken += u64::from(!held);
    }

    fn absorb(&mut self, other: Self) {
        self.checked += other.checked;
        self.broken += other.broken;
    }

    fn line(self) -> String {
        if self.checked == 0 {
            return "not reached".to_owned();
        }
        #[expect(
            clippy::cast_precision_loss,
            reason = "check counts are far below the f64 integer limit"
        )]
        let share = self.broken as f64 / self.checked as f64;
        format!(
            "{:5.1}% broken ({} of {})",
            share * 100.0,
            self.broken,
            self.checked
        )
    }
}

/// Every property for one evaluator.
#[derive(Debug, Default, Clone, Copy)]
struct Counts {
    own_life: Check,
    opponent_life: Check,
    land_drop: Check,
    perspective: Check,
}

impl Counts {
    fn absorb(&mut self, other: &Self) {
        self.own_life.absorb(other.own_life);
        self.opponent_life.absorb(other.opponent_life);
        self.land_drop.absorb(other.land_drop);
        self.perspective.absorb(other.perspective);
    }
}

fn value(
    model: &SeatModel,
    observation: &SimulationEvaluationObservation,
    perspective: PlayerId,
) -> i64 {
    i64::from(model.evaluate(observation, perspective).value())
}

fn with_life(
    observation: &SimulationEvaluationObservation,
    player: PlayerId,
    change: i64,
) -> SimulationEvaluationObservation {
    let mut changed = observation.clone();
    for seat in &mut changed.view.players {
        if seat.id == player {
            // Kept above zero: a life total at or below zero is a loss the
            // rules have not yet applied, which no leaf value is asked about.
            seat.life = (seat.life + change).max(1);
        }
    }
    changed
}

/// Checks every property at one position with more than one decision.
fn check(
    root: &vizier_magic::bot_search::DecisionPosition,
    actions: &[vizier_magic::SimulationDecision],
    actor: PlayerId,
    models: &[SeatModel],
    into: &mut [Counts],
) {
    let observation = root.observe(actor);
    if observation.view.terminal.is_some() {
        return;
    }
    let opponent = if actor == PlayerId(1) {
        PlayerId(2)
    } else {
        PlayerId(1)
    };
    let dropped: Vec<SimulationEvaluationObservation> = actions
        .iter()
        .filter(|action| {
            matches!(
                action.steps.as_slice(),
                [step] if matches!(step.kind, SimulationActionKind::PlayLand(_))
            )
        })
        .filter_map(|action| match root.fork_after(action, EDGE_WORK) {
            Ok(SearchTransition::Complete { position, .. }) if position.actor() == actor => {
                Some(position.observe(actor))
            }
            _ => None,
        })
        .filter(|after| after.view.terminal.is_none())
        .collect();
    let opponent_alive = observation
        .view
        .players
        .iter()
        .any(|seat| seat.id == opponent && seat.life > LIFE);
    for (model, counts) in models.iter().zip(into.iter_mut()) {
        let base = value(model, &observation, actor);
        counts
            .own_life
            .record(value(model, &with_life(&observation, actor, LIFE), actor) >= base);
        if opponent_alive {
            counts
                .opponent_life
                .record(value(model, &with_life(&observation, opponent, -LIFE), actor) >= base);
        }
        for after in &dropped {
            counts.land_drop.record(value(model, after, actor) >= base);
        }
        let theirs = value(model, &observation, opponent);
        if base != 0 && theirs != 0 {
            counts.perspective.record(base.signum() != theirs.signum());
        }
    }
}

/// Plays one game with `driver`, checking every side at each real choice.
fn measure<D: SeatEvaluator>(
    config: &GameConfig<'_>,
    driver: &D,
    models: &[SeatModel],
    into: &mut [Counts],
) -> Result<(), String> {
    let mut live = setup(config)?;
    let started = Instant::now();
    for index in 0..config.max_decisions {
        let view = live.project(PlayerId(1));
        if view.terminal.is_some()
            || view.turn.ordinal > config.max_turns
            || started.elapsed().as_secs_f64() > config.max_seconds
        {
            return Ok(());
        }
        let actor = live.semantic_actor();
        let root = live.omniscient_search_root();
        let actions = root
            .legal_actions(config.limits.actions_per_node)
            .map_err(|error| format!("enumeration: {error:?}"))?;
        let decision = if actions.actions.len() > 1 {
            check(&root, &actions.actions, actor, models, into);
            let searched = vizier_magic::bot_search::minimax(&root, driver, actor, config.limits)
                .map_err(|error| format!("search: {error:?}"))?;
            searched
                .action
                .or(searched.partial_action)
                .or_else(|| actions.actions.first().cloned())
        } else {
            actions.actions.into_iter().next()
        };
        let Some(decision) = decision else {
            return Ok(());
        };
        discriminate::dispatch(&mut live, actor, index, decision)?;
    }
    Ok(())
}

/// The `invariants` mode: `games` shuffles a matchup, each named side
/// checked on the same positions.
///
/// # Errors
/// Reports a side or roster that does not resolve.
pub fn run(pack: &CardPack, games: u64, sides: &[String]) -> Result<(), Box<dyn Error>> {
    if sides.is_empty() {
        return Err("invariants needs at least one side".into());
    }
    let parsed = sides
        .iter()
        .map(|spec| side::Side::parse(spec))
        .collect::<Result<Vec<_>, _>>()?;
    let list = jobs(roster()?, games);
    println!(
        "{} games, {} evaluators checked on the positions they reach",
        list.len(),
        parsed.len()
    );
    let started = Instant::now();
    let measured = parallel::map(
        &list,
        parallel::threads(),
        || {
            (
                vizier_magic::bot_search::MaterialEvaluator::new(pack.clone()),
                parsed
                    .iter()
                    .map(|side| side.evaluator(pack))
                    .collect::<Vec<_>>(),
            )
        },
        |(driver, models), _, job| {
            let decks = decklists(pack, job.first, job.second).ok()?;
            let config = GameConfig {
                pack,
                decks: &decks,
                seed: job.seed,
                max_decisions: MAX_DECISIONS,
                worlds: 1,
                limits: limits(HARVEST_NODES, 1),
                seat_nodes: [None, None],
                seat_step_horizon: [false, false],
                seat_search: Default::default(),
                capture: false,
                capture_stride: 1,
                disclose: Disclosure::Undisclosed,
                max_turns: turn_cap(),
                max_seconds: clock(),
                trace: false,
                omniscient: omniscient(),
            };
            let mut counts = vec![Counts::default(); models.len()];
            measure(&config, driver, models, &mut counts).ok()?;
            Some(counts)
        },
    );
    let mut totals = vec![Counts::default(); parsed.len()];
    let mut games_measured = 0_u64;
    for counts in measured.into_iter().flatten() {
        games_measured += 1;
        for (total, counts) in totals.iter_mut().zip(&counts) {
            total.absorb(counts);
        }
    }
    println!("{games_measured} games measured");
    for (side, total) in parsed.iter().zip(&totals) {
        println!("  {}:", side.name());
        let rows = [
            (format!("own life +{LIFE}"), total.own_life, ""),
            (format!("opponent life -{LIFE}"), total.opponent_life, ""),
            (
                "land drop".to_owned(),
                total.land_drop,
                "  (reported, not required)",
            ),
            (
                "perspective".to_owned(),
                total.perspective,
                "  (reported, not required)",
            ),
        ];
        for (name, check, note) in rows {
            println!("    {name:20} {}{note}", check.line());
        }
    }
    println!("elapsed {:.0}s", started.elapsed().as_secs_f64());
    Ok(())
}

//! Whether a leaf value can tell one candidate decision from another.
//!
//! Every measurement in this program so far scores a value by how well it
//! predicts who won. That is not what a leaf value is for. A search compares
//! the values of the positions its candidate decisions reach, so what it needs
//! is **resolution between siblings**; a value that is right on average and
//! identical across every choice at a position orders nothing and the search
//! falls back on its enumeration order.
//!
//! The first run recorded exactly that failure without naming the quantity:
//! weights that priced the deck were accurate and "barely varies across the
//! decisions the search is choosing between". Generation two is the same
//! shape from the other side, better at predicting outcomes and worse at
//! playing. This measures the thing itself.
//!
//! Two spreads are reported. **Between** is the standard deviation of a
//! value over positions drawn from real games, which is the range the
//! evaluator works in at all. **Within** is the standard deviation over the
//! candidates at one position, averaged over positions. Their ratio is the
//! share of an evaluator's variation that a search can actually use. It is a
//! diagnostic and not a gate: a high ratio does not make a value correct,
//! and a value of zero resolution cannot play whatever its loss.

use std::time::Instant;

use vizier_core::PlayerId;
use vizier_magic::MagicEngine;
use vizier_magic::bot_search::{SearchPosition, SearchTransition};

use super::game::{GameConfig, SeatEvaluator, setup};

/// Rules work one candidate may take while it is being reached.
const EDGE_WORK: u32 = 100_000;

/// What the candidates at a position looked like to an evaluator.
#[derive(Debug, Default, Clone)]
pub struct Spread {
    /// Positions that offered more than one candidate.
    pub positions: u64,
    /// Candidates evaluated across all of them.
    pub candidates: u64,
    /// Positions whose candidates all scored identically.
    pub flat: u64,
    /// Positions where the evaluator put the search's chosen candidate above
    /// the candidate the search ranked second.
    pub agreed: u64,
    /// Positions whose top two candidates differed, so there was an order to
    /// agree or disagree about.
    pub contrasts: u64,
    values: Vec<f64>,
    within: Vec<f64>,
}

impl Spread {
    /// The spread of one value over positions: the range the evaluator works
    /// in at all.
    #[must_use]
    pub fn between(&self) -> f64 {
        deviation(&self.values)
    }

    /// The spread over the candidates at one position, averaged.
    #[must_use]
    pub fn within(&self) -> f64 {
        if self.within.is_empty() {
            return 0.0;
        }
        #[expect(
            clippy::cast_precision_loss,
            reason = "position counts are far below the f64 integer limit"
        )]
        let count = self.within.len() as f64;
        self.within.iter().sum::<f64>() / count
    }

    /// The share of the evaluator's variation a search can use.
    #[must_use]
    pub fn resolution(&self) -> f64 {
        let between = self.between();
        if between <= 0.0 {
            return 0.0;
        }
        self.within() / between
    }

    /// How often the evaluator puts the search's choice above the runner-up.
    /// Half is the coin.
    #[must_use]
    pub fn agreement(&self) -> f64 {
        if self.contrasts == 0 {
            return f64::NAN;
        }
        #[expect(
            clippy::cast_precision_loss,
            reason = "position counts are far below the f64 integer limit"
        )]
        let share = self.agreed as f64 / self.contrasts as f64;
        share
    }

    /// The share of positions the evaluator cannot order at all.
    #[must_use]
    pub fn flat_share(&self) -> f64 {
        if self.positions == 0 {
            return 0.0;
        }
        #[expect(
            clippy::cast_precision_loss,
            reason = "position counts are far below the f64 integer limit"
        )]
        let share = self.flat as f64 / self.positions as f64;
        share
    }

    /// Folds another game's reading into this one.
    pub fn absorb(&mut self, other: &Self) {
        self.positions += other.positions;
        self.candidates += other.candidates;
        self.flat += other.flat;
        self.agreed += other.agreed;
        self.contrasts += other.contrasts;
        self.values.extend(other.values.iter().copied());
        self.within.extend(other.within.iter().copied());
    }

    /// Compares the evaluator's order with the search's on the comparison
    /// that actually decides play: the search's best candidate against its
    /// runner-up.
    ///
    /// The first reading of this used the best against the *worst*, on the
    /// reasoning that the widest contrast gives the cleanest signal. It gives
    /// the cleanest signal because it is the easiest question. A search takes
    /// the argmax, so the candidate it ranked last is the one it never has to
    /// think about; an evaluator can order that pair correctly every time and
    /// still choose wrong at every position. Only the top of the order is
    /// load-bearing.
    fn agree<A: PartialEq>(
        &mut self,
        searched: &[(A, vizier_magic::bot_search::SearchScore)],
        scored: &[(A, f64)],
    ) {
        let mut ranked: Vec<&(A, vizier_magic::bot_search::SearchScore)> =
            searched.iter().collect();
        ranked.sort_by_key(|(_, score)| std::cmp::Reverse(score.value()));
        let [best, runner_up, ..] = ranked.as_slice() else {
            return;
        };
        if best.1.value() == runner_up.1.value() {
            return;
        }
        let find = |wanted: &A| {
            scored
                .iter()
                .find(|(action, _)| action == wanted)
                .map(|(_, value)| *value)
        };
        let (Some(chosen), Some(other)) = (find(&best.0), find(&runner_up.0)) else {
            return;
        };
        self.contrasts += 1;
        if chosen > other {
            self.agreed += 1;
        }
    }

    fn record(&mut self, values: &[f64]) {
        if values.len() < 2 {
            return;
        }
        self.positions += 1;
        self.candidates += values.len() as u64;
        let spread = deviation(values);
        if spread == 0.0 {
            self.flat += 1;
        }
        self.within.push(spread);
        self.values.extend(values.iter().copied());
    }
}

fn deviation(values: &[f64]) -> f64 {
    if values.len() < 2 {
        return 0.0;
    }
    #[expect(
        clippy::cast_precision_loss,
        reason = "value counts are far below the f64 integer limit"
    )]
    let count = values.len() as f64;
    let mean = values.iter().sum::<f64>() / count;
    (values
        .iter()
        .map(|value| (value - mean) * (value - mean))
        .sum::<f64>()
        / count)
        .sqrt()
}

/// Plays one game with `driver` and measures what `measured` saw at every
/// decision that offered a choice.
///
/// The game is played by a search so the positions are ones a real game
/// reaches, and the evaluator under measurement never chooses: it only
/// scores, so two evaluators are measured over comparable trajectories.
pub(crate) fn measure<D: SeatEvaluator, E: SeatEvaluator>(
    config: &GameConfig<'_>,
    driver: &D,
    measured: &E,
    into: &mut Spread,
) -> Result<(), String> {
    let mut live = setup(config)?;
    // The same clock the capture keeps. Without it this loop is bounded only
    // by the decision budget, and since it searches every candidate at every
    // decision on top of the driver's own search, one long game holds a
    // thread for hours after the rest of the batch is done. A truncated game
    // costs coverage of late positions and nothing else: every statistic
    // here is per position.
    let deadline = Instant::now();
    for index in 0..config.max_decisions {
        let view = live.project(PlayerId(1));
        if view.terminal.is_some() || view.turn.ordinal > config.max_turns {
            return Ok(());
        }
        if deadline.elapsed().as_secs_f64() > config.max_seconds {
            return Ok(());
        }
        let actor = live.semantic_actor();
        let root = live.omniscient_search_root();
        let actions = root
            .legal_actions(config.limits.actions_per_node)
            .map_err(|error| format!("enumeration: {error:?}"))?;
        let mut scored = Vec::with_capacity(actions.actions.len());
        if actions.actions.len() > 1 {
            for action in &actions.actions {
                if let Ok(SearchTransition::Complete { position, .. }) =
                    root.fork_after(action, EDGE_WORK)
                {
                    let observation = position.observe(actor);
                    scored.push((
                        action.clone(),
                        f64::from(measured.evaluate(&observation, actor).value()),
                    ));
                }
            }
            into.record(&scored.iter().map(|(_, value)| *value).collect::<Vec<_>>());
        }
        let decision = if actions.actions.len() == 1 {
            actions.actions.into_iter().next()
        } else {
            let searched = vizier_magic::bot_search::minimax(&root, driver, actor, config.limits)
                .map_err(|error| format!("search: {error:?}"))?;
            into.agree(&searched.root_values, &scored);
            searched
                .action
                .or(searched.partial_action)
                .or_else(|| actions.actions.into_iter().next())
        };
        let Some(decision) = decision else {
            return Ok(());
        };
        dispatch(&mut live, actor, index, decision)?;
    }
    Ok(())
}

/// Plays `decision` on the live engine, one protocol step at a time.
pub(crate) fn dispatch(
    live: &mut MagicEngine,
    actor: PlayerId,
    index: u64,
    decision: vizier_magic::SimulationDecision,
) -> Result<(), String> {
    use vizier_core::{ActorId, ClientCommandId};
    for (offset, action) in decision.steps.into_iter().enumerate() {
        let offset = u64::try_from(offset).unwrap_or(0);
        let (meta, command) = live
            .semantic_dispatch(
                &action,
                ActorId(u64::from(actor.0)),
                ClientCommandId(100_000 + index * 64 + offset),
            )
            .map_err(|error| format!("dispatch: {error:?}"))?;
        match live.submit(meta, command) {
            vizier_magic::MagicOutcome::Rejected(_)
            | vizier_magic::MagicOutcome::Faulted(_)
            | vizier_magic::MagicOutcome::DecisionAborted
            | vizier_magic::MagicOutcome::WorkYield(_) => {
                return Err(format!("live refused {:?}", action.kind));
            }
            _ => {}
        }
    }
    Ok(())
}

/// Prints one evaluator's reading.
pub fn report(name: &str, spread: &Spread) {
    println!(
        "  {name:28} resolution {:>6.3}  agreement {:>6.3}  flat {:>5.1}%  \
         between {:>9.0}  within {:>9.0}  over {} positions, {} contrasts",
        spread.resolution(),
        spread.agreement(),
        spread.flat_share() * 100.0,
        spread.between(),
        spread.within(),
        spread.positions,
        spread.contrasts
    );
}

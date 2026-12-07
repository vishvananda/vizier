//! Positions with a known right answer, and what an evaluator does with them.
//!
//! Every offline measurement this program has tried scores a leaf value
//! against something the leaf value's own family produced: an outcome many
//! decisions away, its own variance, or a shallow search built on one of the
//! evaluators being compared. Four of them have now been satisfied by models
//! that played worse. The defect they share is that none holds a standard of
//! correctness independent of the thing measured, which is why the arena --
//! where the standard is winning -- has been the only measurement that
//! tracked play, and why it costs two hours.
//!
//! [`vizier_magic::bot_search::prove`] is such a standard. It searches decision
//! edges to terminals with **no horizon evaluation** at all, so when it
//! reports a position proven, the acting seat can force a win from it as a
//! matter of fact and not of opinion. A candidate that keeps the proof is
//! right and one that throws it away is wrong, and no evaluator was consulted
//! to say so.
//!
//! A case is therefore cheap to store and cheap to replay. It holds the decks
//! it came from, the shuffle, and the index of every action taken to reach the
//! position -- indices, because enumeration is deterministic, so replaying
//! needs no search and costs engine transitions rather than nodes. Building
//! the corpus runs the prover; scoring against it never does.
//!
//! Under a turn objective every proven line ends inside the turn, so what
//! these cases measure is lethal: the position is winnable now and the
//! question is whether the evaluator takes it.

use std::fmt::Write as _;

use vizier_core::PlayerId;
use vizier_magic::bot_search::{
    ObjectivePosition, ProofLimits, ProofValue, SearchPosition, SearchTransition, TurnObjective,
    prove,
};
use vizier_magic::{MagicEngine, SimulationDecision};

use super::game::{GameConfig, SeatEvaluator, setup};

/// Rules work one candidate may take while it is being reached.
const EDGE_WORK: u32 = 100_000;

/// The header a case file starts with.
const HEADER: &str = "vizier-tactics-v1";

/// One position whose right answers are known.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Case {
    pub first: String,
    pub second: String,
    pub seed: u64,
    /// The index of each action taken from the start to reach the position.
    pub script: Vec<u32>,
    /// The seat to move, which is the seat the win is proven for.
    pub actor: u32,
    /// Candidate indices at the position that keep the forced win.
    pub winning: Vec<u32>,
    /// Candidate indices that throw it away. A case is only kept when both
    /// lists have something in them, because a position whose every move
    /// wins asks the evaluator nothing.
    pub losing: Vec<u32>,
}

impl Case {
    /// How many candidates the position offered.
    #[must_use]
    pub fn candidates(&self) -> usize {
        self.winning.len() + self.losing.len()
    }

    /// The share of candidates that win, which is what an evaluator choosing
    /// at random would score. A case set's mean is the floor every reported
    /// number should be read against.
    #[must_use]
    pub fn chance(&self) -> f64 {
        if self.candidates() == 0 {
            return 0.0;
        }
        #[expect(
            clippy::cast_precision_loss,
            reason = "candidate counts are far below the f64 integer limit"
        )]
        let share = self.winning.len() as f64 / self.candidates() as f64;
        share
    }
}

/// Writes a case set as text, so it diffs and can be read.
#[must_use]
pub fn to_text(cases: &[Case]) -> String {
    let mut text = format!("{HEADER} {}\n", cases.len());
    for case in cases {
        let join = |values: &[u32]| {
            values
                .iter()
                .map(ToString::to_string)
                .collect::<Vec<_>>()
                .join(",")
        };
        let _ = writeln!(
            text,
            "{} {} {} {} | {} | {} | {}",
            case.first,
            case.second,
            case.seed,
            case.actor,
            join(&case.script),
            join(&case.winning),
            join(&case.losing),
        );
    }
    text
}

/// What can be wrong with a case file.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum CaseError {
    /// The file is empty or its first line is not this format's header.
    Header,
    /// A line the reader could not make a case out of.
    Line { number: usize },
}

impl std::fmt::Display for CaseError {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Header => formatter.write_str("unrecognized case file header"),
            Self::Line { number } => write!(formatter, "unparsable case on line {number}"),
        }
    }
}

impl std::error::Error for CaseError {}

/// Reads a case set back.
///
/// # Errors
/// Reports a missing or unrecognized header and any unparsable line.
pub fn from_text(text: &str) -> Result<Vec<Case>, CaseError> {
    let mut lines = text.lines();
    let header = lines.next().ok_or(CaseError::Header)?;
    if !header.starts_with(HEADER) {
        return Err(CaseError::Header);
    }
    let mut cases = Vec::new();
    for (number, line) in lines.enumerate() {
        if line.trim().is_empty() {
            continue;
        }
        cases.push(parse(line).ok_or(CaseError::Line { number: number + 2 })?);
    }
    Ok(cases)
}

fn parse(line: &str) -> Option<Case> {
    let mut parts = line.split('|');
    let mut head = parts.next()?.split_whitespace();
    let case = Case {
        first: head.next()?.to_owned(),
        second: head.next()?.to_owned(),
        seed: head.next()?.parse().ok()?,
        actor: head.next()?.parse().ok()?,
        script: numbers(parts.next()?)?,
        winning: numbers(parts.next()?)?,
        losing: numbers(parts.next()?)?,
    };
    Some(case)
}

fn numbers(field: &str) -> Option<Vec<u32>> {
    field
        .split(',')
        .map(str::trim)
        .filter(|value| !value.is_empty())
        .map(|value| value.parse().ok())
        .collect()
}

/// Whether a proof is worth attempting here: the prover is bounded but a
/// position with no win in it still spends the whole budget finding that
/// out, so cheap arithmetic goes first. Under a turn objective a win has to
/// come this turn, and it cannot come from less power than the opponent has
/// life.
fn lethal_is_plausible(live: &MagicEngine, actor: PlayerId) -> bool {
    let view = live.project(actor);
    view.players
        .iter()
        .filter(|player| player.id != actor)
        .all(|player| player.life <= LETHAL_LIFE)
}

/// Opposing life above which a forced win this turn is not worth looking for
/// on these decks. Twelve is above the largest board either roster fields.
const LETHAL_LIFE: i64 = 12;

/// Nodes the proof at a position may visit. A win that needs more than this
/// is not a tactic an evaluator could reasonably be asked to see, and a
/// position with no win in it spends the whole budget discovering that, so
/// this bound is paid at every attempt rather than at every success.
const PROOF_NODES: u64 = 3_000;

/// Nodes the proof of one candidate may visit. A child of a proven position
/// is one ply from a settled answer and needs far less than the position
/// did; the first build gave children the full budget and a position with a
/// hundred candidates cost four million nodes.
const CHILD_NODES: u64 = 2_000;

/// Candidates examined at a position. Wide combat boards enumerate into the
/// hundreds and a case does not get better for holding all of them.
const MAX_CANDIDATES: usize = 24;

/// Cases taken from one game, and how many decisions have to pass between
/// them. Consecutive decisions in one endgame are nearly the same position,
/// so an unbounded harvest spends its budget collecting one tactic many
/// times.
const MAX_CASES_PER_GAME: usize = 3;
const DECISIONS_BETWEEN_CASES: u64 = 4;

/// Proof attempts one game may make, successful or not.
///
/// Capping the cases kept does not cap the cost: a position with no forced
/// win in it spends the whole budget discovering that and keeps nothing, and
/// an endgame can sit below the life gate for twenty turns. The first
/// harvest capped only the successes and ran for hours.
const MAX_ATTEMPTS_PER_GAME: u64 = 40;

/// Plays one game and keeps every position where the acting seat can force a
/// win and at least one of its candidates throws it away.
///
/// The driver only decides which positions come up. Nothing it says is
/// recorded: the verdicts are the prover's, and the prover consults no
/// evaluator at all.
///
/// That is why the driver should be cheap, and why the first version of this
/// was wrong to make it a real search. Building a case set is not an arena
/// and does not need arena-strength play; the positions only have to be ones
/// a game could reach. `harvest_mode` drives at depth one for that reason.
pub(crate) fn harvest<D: SeatEvaluator>(
    config: &GameConfig<'_>,
    driver: &D,
    names: (&str, &str),
    into: &mut Vec<Case>,
) -> Result<Attempts, String> {
    let mut live = setup(config)?;
    let mut script: Vec<u32> = Vec::new();
    let mut attempts = Attempts::default();
    let mut taken_here = 0_usize;
    let mut last_case: Option<u64> = None;
    // The same clock the capture keeps. Without one this loop is bounded
    // only by the decision budget, and a handful of long games hold their
    // threads for hours after the rest of the batch is done.
    let deadline = std::time::Instant::now();
    for index in 0..config.max_decisions {
        let view = live.project(PlayerId(1));
        if view.terminal.is_some() || view.turn.ordinal > config.max_turns {
            return Ok(attempts);
        }
        if deadline.elapsed().as_secs_f64() > config.max_seconds {
            return Ok(attempts);
        }
        let actor = live.semantic_actor();
        let root = live.omniscient_search_root();
        let actions = root
            .legal_actions(config.limits.actions_per_node)
            .map_err(|error| format!("enumeration: {error:?}"))?;
        let spaced = last_case.is_none_or(|at| index >= at + DECISIONS_BETWEEN_CASES);
        if actions.actions.len() > 1
            && taken_here < MAX_CASES_PER_GAME
            && attempts.tried < MAX_ATTEMPTS_PER_GAME
            && spaced
            && lethal_is_plausible(&live, actor)
        {
            attempts.tried += 1;
            let (found, was_proven) = examine(&root, &actions.actions, actor, view.turn.ordinal);
            attempts.proven += u64::from(was_proven);
            if let Some(case) = found {
                attempts.kept += 1;
                taken_here += 1;
                last_case = Some(index);
                into.push(Case {
                    first: names.0.to_owned(),
                    second: names.1.to_owned(),
                    seed: config.seed,
                    script: script.clone(),
                    actor: actor.0,
                    winning: case.0,
                    losing: case.1,
                });
            }
        }
        let decision = if actions.actions.len() == 1 {
            actions.actions.first().cloned()
        } else {
            {
                let searched =
                    vizier_magic::bot_search::minimax(&root, driver, actor, config.limits)
                        .map_err(|error| format!("search: {error:?}"))?;
                searched
                    .action
                    .or(searched.partial_action)
                    .or_else(|| actions.actions.first().cloned())
            }
        };
        let Some(decision) = decision else {
            return Ok(attempts);
        };
        let taken = actions
            .actions
            .iter()
            .position(|action| *action == decision)
            .ok_or("the search chose an action the enumeration did not offer")?;
        script.push(u32::try_from(taken).map_err(|_| "action index out of range")?);
        dispatch(&mut live, actor, index, decision)?;
    }
    Ok(attempts)
}

/// Where the harvest's cost went, which is the only way to tune it.
///
/// The first build kept 6 cases from 2,616 attempts and took under three
/// hours to do it, and nothing in the output said whether the loss was at
/// the position or at its candidates.
#[derive(Debug, Default, Clone, Copy)]
pub struct Attempts {
    /// Positions a proof was attempted at.
    pub tried: u64,
    /// Positions the acting seat could force a win from.
    pub proven: u64,
    /// Proven positions where some candidate was also shown to throw the win
    /// away, which is what makes a case ask a question.
    pub kept: u64,
}

impl Attempts {
    pub const fn absorb(&mut self, other: Self) {
        self.tried += other.tried;
        self.proven += other.proven;
        self.kept += other.kept;
    }
}

/// How the prover split a position's candidates: those that keep the forced
/// win and those that throw it away. A candidate the budget could not settle
/// is in neither, because a case only ever claims what was established.
type Split = (Vec<u32>, Vec<u32>);

/// Proves the position, then every candidate, and splits them. The split is
/// `None` unless the position is won and some candidate loses it; the flag
/// says whether the position itself was won, so a run can tell a rare tactic
/// from a budget that cannot settle the candidates.
fn examine(
    root: &vizier_magic::bot_search::DecisionPosition,
    actions: &[SimulationDecision],
    actor: PlayerId,
    turn: u64,
) -> (Option<Split>, bool) {
    let objective = TurnObjective {
        player: actor,
        last_turn: turn,
    };
    let limits = ProofLimits {
        max_nodes: PROOF_NODES,
        actions_per_node: actions.len().max(1),
        ..ProofLimits::default()
    };
    let position = ObjectivePosition::new(root.clone(), Some(objective));
    match prove(&position, actor, limits) {
        Ok(report) if report.value == ProofValue::Proven => {}
        _ => return (None, false),
    }
    let child_limits = ProofLimits {
        max_nodes: CHILD_NODES,
        ..limits
    };
    let mut winning = Vec::new();
    let mut losing = Vec::new();
    for (index, action) in actions.iter().take(MAX_CANDIDATES).enumerate() {
        let Ok(index) = u32::try_from(index) else {
            continue;
        };
        let Ok(SearchTransition::Complete {
            position: child, ..
        }) = position.fork_after(action, EDGE_WORK)
        else {
            continue;
        };
        // A child that cannot be settled within the budget is left out of
        // both lists rather than guessed at. A case only ever claims what
        // the prover established.
        match prove(&child, actor, child_limits).map(|report| report.value) {
            Ok(ProofValue::Proven) => winning.push(index),
            Ok(ProofValue::Refuted) => losing.push(index),
            Ok(ProofValue::Unknown) | Err(_) => {}
        }
    }
    if winning.is_empty() || losing.is_empty() {
        return (None, true);
    }
    (Some((winning, losing)), true)
}

/// Replays a case to its position, taking recorded actions rather than
/// searching for them, so a case costs engine transitions and no nodes.
pub(crate) fn replay(
    config: &GameConfig<'_>,
    case: &Case,
) -> Result<vizier_magic::bot_search::DecisionPosition, String> {
    let mut live = setup(config)?;
    for (index, taken) in case.script.iter().enumerate() {
        let actor = live.semantic_actor();
        let actions = live
            .omniscient_search_root()
            .legal_actions(config.limits.actions_per_node)
            .map_err(|error| format!("enumeration: {error:?}"))?;
        let decision = actions
            .actions
            .into_iter()
            .nth(*taken as usize)
            .ok_or("the recorded action index is outside this enumeration")?;
        dispatch(
            &mut live,
            actor,
            u64::try_from(index).unwrap_or(0),
            decision,
        )?;
    }
    Ok(live.omniscient_search_root())
}

/// Whether `evaluator` picks a candidate that keeps the forced win.
///
/// The choice is the evaluator's own, at depth one, because a case is about
/// the value and not about the search: every candidate is scored and the best
/// is taken. Ties go to the lowest index, which is the enumeration order a
/// search would also fall back on.
pub(crate) fn solves<E: SeatEvaluator>(
    config: &GameConfig<'_>,
    case: &Case,
    evaluator: &E,
) -> Result<bool, String> {
    let root = replay(config, case)?;
    let actor = PlayerId(case.actor);
    let actions = root
        .legal_actions(config.limits.actions_per_node)
        .map_err(|error| format!("enumeration: {error:?}"))?;
    let mut best: Option<(i32, u32)> = None;
    for (index, action) in actions.actions.iter().enumerate() {
        let Ok(SearchTransition::Complete { position, .. }) = root.fork_after(action, EDGE_WORK)
        else {
            continue;
        };
        let value = evaluator.evaluate(&position.observe(actor), actor).value();
        let index = u32::try_from(index).map_err(|_| "action index out of range")?;
        if best.is_none_or(|(score, _)| value > score) {
            best = Some((value, index));
        }
    }
    let Some((_, chosen)) = best else {
        return Err("no candidate could be reached".to_owned());
    };
    Ok(case.winning.contains(&chosen))
}

fn dispatch(
    live: &mut MagicEngine,
    actor: PlayerId,
    index: u64,
    decision: SimulationDecision,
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

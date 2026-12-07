//! Couple one actor's reversible transaction before returning to determinized
//! committed search. Shared choices never use individual-world TT values.

use super::ensemble::common_actions;
use super::minimax::{Runner, Traversal, Value};
use super::{SearchError, SearchEvaluator, SearchPosition};

pub(super) fn action_value<P: SearchPosition, E: SearchEvaluator<P::Observation>>(
    worlds: &[P],
    runners: &mut [Runner<'_, P, E>],
    action: &P::Action,
    depth: u16,
) -> Result<Traversal<Vec<Value>>, SearchError<P::Error>> {
    if let [world] = worlds {
        return Ok(match runners[0].action_value(world, action, depth)? {
            Traversal::Complete(score) => Traversal::Complete(vec![score]),
            Traversal::NoProgress => Traversal::NoProgress,
            Traversal::Interrupted => Traversal::Interrupted,
        });
    }
    scoped(worlds, runners, false, |runners| {
        advance(worlds, runners, action, depth)
    })
}

fn advance<P: SearchPosition, E: SearchEvaluator<P::Observation>>(
    worlds: &[P],
    runners: &mut [Runner<'_, P, E>],
    action: &P::Action,
    depth: u16,
) -> Result<Traversal<Vec<Value>>, SearchError<P::Error>> {
    let viewer = runners[0].perspective();
    let mut children = Vec::with_capacity(worlds.len());
    let mut cost = 0_u16;
    let mut planning = false;
    for (world, runner) in worlds.iter().zip(runners.iter_mut()) {
        let Some((child, current_cost)) = runner.expand(world, action)? else {
            return Ok(Traversal::Interrupted);
        };
        super::minimax::count_edge(world, action, world.actor() == viewer, depth == 0);
        planning |= current_cost == 0 && child.actor() == viewer;
        cost = cost.max(current_cost);
        children.push(child);
    }
    // Reversible planning keeps the move with the viewer, and continues
    // jointly; the worlds' actors are then checked against each other. A
    // pass that hands priority over costs nothing either, but the move is
    // the other player's, and a world where that player's reply is forced
    // has moved on: the reply is read as a committed step, at the highest
    // cost any world charged. Planning in one world and progress in
    // another is a conditional planning/commit boundary, which needs a
    // richer information model: no world may silently pick its own
    // continuation.
    if planning && cost == 0 {
        scoped(&children, runners, true, |runners| {
            continue_planning(&children, runners, depth)
        })
    } else if planning {
        Err(SearchError::HorizonCostViolation)
    } else {
        committed_values(&children, runners, depth.saturating_sub(cost))
    }
}

fn continue_planning<P: SearchPosition, E: SearchEvaluator<P::Observation>>(
    worlds: &[P],
    runners: &mut [Runner<'_, P, E>],
    depth: u16,
) -> Result<Traversal<Vec<Value>>, SearchError<P::Error>> {
    let viewer = runners[0].perspective();
    let available = common_actions(worlds, viewer, runners[0].limits())?;
    for runner in runners.iter_mut() {
        runner.truncated |= !available.complete;
    }
    let mut best: Option<Vec<Value>> = None;
    for action in &available.actions {
        match advance(worlds, runners, action, depth)? {
            Traversal::Complete(scores) => {
                if best
                    .as_ref()
                    .is_none_or(|previous| sum(&scores) > sum(previous))
                {
                    best = Some(scores);
                }
            }
            Traversal::NoProgress => {}
            Traversal::Interrupted => return Ok(Traversal::Interrupted),
        }
    }
    Ok(best.map_or_else(
        || {
            if available.enumeration_complete {
                Traversal::NoProgress
            } else {
                Traversal::Interrupted
            }
        },
        Traversal::Complete,
    ))
}

fn sum(values: &[Value]) -> i64 {
    values
        .iter()
        .map(|value| i64::from(value.score.value()))
        .sum()
}

fn committed_values<P: SearchPosition, E: SearchEvaluator<P::Observation>>(
    worlds: &[P],
    runners: &mut [Runner<'_, P, E>],
    depth: u16,
) -> Result<Traversal<Vec<Value>>, SearchError<P::Error>> {
    let mut scores = Vec::with_capacity(worlds.len());
    for (world, runner) in worlds.iter().zip(runners.iter_mut()) {
        match runner.committed_value(world, depth)? {
            Traversal::Complete(score) => scores.push(score),
            Traversal::NoProgress => return Ok(Traversal::NoProgress),
            Traversal::Interrupted => return Ok(Traversal::Interrupted),
        }
    }
    Ok(Traversal::Complete(scores))
}

/// Release every entered ancestor even on a later world's cycle, work limit or
/// adapter error. Root actions seed ancestors without charging a visited node.
fn scoped<'evaluator, P: SearchPosition, E: SearchEvaluator<P::Observation>, T>(
    worlds: &[P],
    runners: &mut [Runner<'evaluator, P, E>],
    count_nodes: bool,
    visit: impl FnOnce(&mut [Runner<'evaluator, P, E>]) -> Result<Traversal<T>, SearchError<P::Error>>,
) -> Result<Traversal<T>, SearchError<P::Error>> {
    let mut entered = Vec::with_capacity(worlds.len());
    let mut stopped = None;
    for (world, runner) in worlds.iter().zip(runners.iter_mut()) {
        match runner.enter_joint(world, count_nodes) {
            Traversal::Complete(key) => entered.push(key),
            Traversal::NoProgress => {
                stopped = Some(Traversal::NoProgress);
                break;
            }
            Traversal::Interrupted => {
                stopped = Some(Traversal::Interrupted);
                break;
            }
        }
    }
    let result = if let Some(stopped) = stopped {
        Ok(stopped)
    } else {
        visit(runners)
    };
    for (runner, key) in runners.iter_mut().zip(entered) {
        runner.leave_joint(key);
    }
    result
}

#[cfg(test)]
#[path = "joint_planning_tests.rs"]
mod tests;

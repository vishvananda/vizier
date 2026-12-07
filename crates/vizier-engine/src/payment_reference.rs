//! Frozen allocator from ce70f5f114, used only by tests and diagnostics.
//! Keep the original BFS and validation independent of production fast paths.
use super::Allocation;

/// Allocate quantities, reassigning earlier matches along residual paths.
/// Invalid dimensions, indices, negative quantities or overflow return `None`.
#[must_use]
pub(super) fn allocate(
    capacities: &[i64],
    requirements: &[i64],
    eligible: &[Vec<usize>],
    order: &[usize],
    covered: &[bool],
) -> Option<Allocation> {
    if requirements.len() != eligible.len()
        || requirements.len() != covered.len()
        || order.len() != requirements.len()
        || capacities.iter().chain(requirements).any(|n| *n < 0)
        || eligible.iter().flatten().any(|i| *i >= capacities.len())
    {
        return None;
    }
    let mut seen = vec![false; requirements.len()];
    for &index in order {
        if index >= seen.len() || seen[index] {
            return None;
        }
        seen[index] = true;
    }
    let mut available = capacities.to_vec();
    let mut allocation = Allocation {
        paid: vec![vec![0; capacities.len()]; requirements.len()],
        unpaid: requirements.to_vec(),
    };
    for &index in order {
        if covered[index] {
            allocation.unpaid[index] = 0;
            continue;
        }
        while allocation.unpaid[index] > 0 {
            let Some(path) = allocation_path(index, eligible, &allocation.paid, &available) else {
                break;
            };
            let mut amount = allocation.unpaid[index].min(available[path.last()?.1]);
            for pair in path.windows(2) {
                amount = amount.min(allocation.paid[pair[1].0][pair[0].1]);
            }
            for (step, &(requirement, unit)) in path.iter().enumerate() {
                allocation.paid[requirement][unit] =
                    allocation.paid[requirement][unit].checked_add(amount)?;
                if let Some(next) = path.get(step + 1) {
                    allocation.paid[next.0][unit] -= amount;
                } else {
                    available[unit] -= amount;
                }
            }
            allocation.unpaid[index] -= amount;
        }
    }
    Some(allocation)
}

/// Breadth-first residual search keeps direct matches and pool-order ties stable,
/// while permitting earlier allocations to move when a later cost needs them.
fn allocation_path(
    start: usize,
    eligible: &[Vec<usize>],
    paid: &[Vec<i64>],
    available: &[i64],
) -> Option<Vec<(usize, usize)>> {
    let mut queue = std::collections::VecDeque::from([start]);
    let mut parents = vec![None; eligible.len()];
    let mut visited = vec![false; eligible.len()];
    visited[start] = true;
    while let Some(requirement) = queue.pop_front() {
        for &unit in &eligible[requirement] {
            if available[unit] > 0 {
                let mut path = vec![(requirement, unit)];
                let mut cursor = requirement;
                while let Some((parent, through)) = parents[cursor] {
                    path.push((parent, through));
                    cursor = parent;
                }
                path.reverse();
                return Some(path);
            }
            for next in 0..eligible.len() {
                if !visited[next] && paid[next][unit] > 0 {
                    visited[next] = true;
                    parents[next] = Some((requirement, unit));
                    queue.push_back(next);
                }
            }
        }
    }
    None
}

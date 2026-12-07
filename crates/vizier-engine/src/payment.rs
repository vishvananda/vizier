//! Capacity-aware resource matching extracted from Magic's mana allocator.
//! Games supply eligibility, priority and unlimited-resource permissions.

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Allocation {
    pub paid: Vec<Vec<i64>>,
    pub unpaid: Vec<i64>,
}

/// Allocate quantities, reassigning earlier matches along residual paths.
/// Invalid dimensions, indices, negative quantities or overflow return `None`.
#[must_use]
pub fn allocate(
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
            let path = path.as_slice();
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

enum AllocationPath {
    Direct([(usize, usize); 1]),
    Residual(Vec<(usize, usize)>),
}

impl AllocationPath {
    fn as_slice(&self) -> &[(usize, usize)] {
        match self {
            Self::Direct(path) => path,
            Self::Residual(path) => path,
        }
    }
}

/// Breadth-first residual search keeps direct matches and pool-order ties stable,
/// while permitting earlier allocations to move when a later cost needs them.
fn allocation_path(
    start: usize,
    eligible: &[Vec<usize>],
    paid: &[Vec<i64>],
    available: &[i64],
) -> Option<AllocationPath> {
    // BFS finishes this requirement before visiting any reassignment. Keep
    // its first available unit without allocating the residual-search buffers.
    if let Some(&unit) = eligible[start].iter().find(|&&unit| available[unit] > 0) {
        return Some(AllocationPath::Direct([(start, unit)]));
    }
    // A path needs an eligible first edge and a free unit at its end.
    if eligible[start].is_empty() || available.iter().all(|&amount| amount == 0) {
        return None;
    }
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
                return Some(AllocationPath::Residual(path));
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

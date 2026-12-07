//! Pending trigger records and controller-ordered stack placement.
//!
//! Games own observation, origin/capture payloads and stack objects. A placement
//! pass groups waiting invocations in active-player order, then requires each
//! controller's complete permutation before its group can enter the stack.

use std::collections::{BTreeMap, BTreeSet, VecDeque};

/// Expand distinct observed definitions into their currently active instances.
/// The game's count hook accounts for printed abilities and independent grants.
///
/// # Errors
/// Returns the first count-hook error without a partial observation batch.
pub fn expand_instances<I: Copy + Ord, E>(
    definitions: impl IntoIterator<Item = I>,
    mut count: impl FnMut(I) -> Result<usize, E>,
) -> Result<Vec<I>, E> {
    let mut instances = Vec::new();
    for definition in definitions.into_iter().collect::<BTreeSet<_>>() {
        instances.extend(std::iter::repeat_n(definition, count(definition)?));
    }
    Ok(instances)
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PendingTrigger<I, O, P, E, C> {
    pub id: I,
    pub origin: O,
    pub placement: TriggerPlacement,
    pub controller: P,
    pub caused_by: E,
    pub captured: C,
}

/// Ordered observations awaiting placement on a game-owned stack.
pub type PendingTriggers<I, O, P, E, C> = VecDeque<PendingTrigger<I, O, P, E, C>>;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TriggerPlacement {
    Waiting,
    Ready,
    Ordered,
}

impl TriggerPlacement {
    #[must_use]
    pub const fn tag(self) -> u8 {
        match self {
            Self::Waiting => 1,
            Self::Ready => 2,
            Self::Ordered => 3,
        }
    }
}

pub fn begin_pass<I, O, P: Copy + Eq, E, C>(
    queue: &mut PendingTriggers<I, O, P, E, C>,
    ring: &[P],
    active: P,
) {
    let active = ring
        .iter()
        .position(|player| *player == active)
        .unwrap_or(0);
    queue.make_contiguous().sort_by_key(|trigger| {
        ring.iter()
            .position(|player| *player == trigger.controller)
            .map_or(ring.len(), |index| {
                (index + ring.len() - active) % ring.len()
            })
    });
    for trigger in queue {
        trigger.placement = TriggerPlacement::Ready;
    }
}

#[must_use]
pub fn order_candidates<I: Copy, O, P: Copy + Eq, E, C>(
    queue: &PendingTriggers<I, O, P, E, C>,
) -> Option<(P, Vec<I>)> {
    let first = queue.front()?;
    if first.placement != TriggerPlacement::Ready {
        return None;
    }
    let group = queue
        .iter()
        .take_while(|value| {
            value.placement == TriggerPlacement::Ready && value.controller == first.controller
        })
        .map(|value| value.id)
        .collect::<Vec<_>>();
    (group.len() > 1).then_some((first.controller, group))
}

/// Reorder only the ready front group; refusal leaves the original queue intact.
#[must_use]
pub fn ordered<I: Copy + Ord, O: Clone, P: Copy + Eq, E: Clone, C: Clone>(
    before: &PendingTriggers<I, O, P, E, C>,
    player: P,
    order: &[I],
) -> Option<PendingTriggers<I, O, P, E, C>> {
    let (controller, candidates) = order_candidates(before)?;
    if controller != player
        || order.len() != candidates.len()
        || order.iter().copied().collect::<BTreeSet<_>>() != candidates.into_iter().collect()
    {
        return None;
    }
    let records = before
        .iter()
        .take(order.len())
        .map(|value| (value.id, value))
        .collect::<BTreeMap<_, _>>();
    let mut after = VecDeque::with_capacity(before.len());
    for id in order {
        let mut value = (**records.get(id)?).clone();
        value.placement = TriggerPlacement::Ordered;
        after.push_back(value);
    }
    after.extend(before.iter().skip(order.len()).cloned());
    Some(after)
}

#[cfg(test)]
mod tests {
    use super::*;
    type Invocation = PendingTrigger<u8, u8, u8, u64, Vec<u8>>;
    fn queue(players: &[u8]) -> VecDeque<Invocation> {
        players
            .iter()
            .zip(0_u8..)
            .map(|(&controller, id)| PendingTrigger {
                id,
                origin: id + 10,
                controller,
                caused_by: 99,
                captured: vec![id, controller],
                placement: TriggerPlacement::Waiting,
            })
            .collect()
    }
    #[test]
    fn placement_pass_is_stable_in_rotated_turn_order() {
        let mut records = queue(&[1, 3, 2, 1, 2, 3]);
        assert_eq!(order_candidates(&records), None);
        begin_pass(&mut records, &[1, 2, 3], 2);
        assert_eq!(
            records.iter().map(|record| record.id).collect::<Vec<_>>(),
            [2, 4, 1, 5, 0, 3]
        );
        assert!(
            records
                .iter()
                .all(|record| record.placement == TriggerPlacement::Ready)
        );
        assert_eq!(order_candidates(&records), Some((2, vec![2, 4])));
        let sorted = ordered(&records, 2, &[4, 2]).unwrap();
        assert_eq!(sorted[0].captured, vec![4, 2]);
        assert_eq!(sorted[0].origin, 14);
        assert_eq!(sorted[0].caused_by, 99);
        assert_eq!(sorted[0].placement, TriggerPlacement::Ordered);
        assert_eq!(order_candidates(&sorted), None);
        assert_eq!(
            sorted.iter().skip(2).collect::<Vec<_>>(),
            records.iter().skip(2).collect::<Vec<_>>()
        );
        assert_eq!(records[0].placement, TriggerPlacement::Ready);
    }
    #[test]
    fn ordering_refuses_wrong_controller_and_non_permutations() {
        let mut records = queue(&[1, 1, 2]);
        begin_pass(&mut records, &[1, 2], 1);
        let original = records.clone();
        for (owner, order) in [
            (2, vec![0, 1]),
            (1, vec![0]),
            (1, vec![0, 0]),
            (1, vec![0, 2]),
            (1, vec![0, 1, 2]),
        ] {
            assert!(ordered(&records, owner, &order).is_none());
            assert_eq!(records, original);
        }
        records.pop_front();
        assert_eq!(order_candidates(&records), None);
        records.clear();
        begin_pass(&mut records, &[], 1);
        assert_eq!(order_candidates(&records), None);
    }
}

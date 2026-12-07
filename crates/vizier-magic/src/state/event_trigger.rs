use std::collections::{BTreeMap, BTreeSet, VecDeque};

use super::{EventApplyError, MagicState, PendingTrigger, mutate_flow, replace_checked};
use crate::state::{FlowId, GameInstanceId, TriggerId};

/// Queue insertion allocates trigger identities. Reordering and removal retain
/// them; neither can rewind the cursor or reuse a retired trigger identity.
pub(super) fn replace_pending(
    state: &mut MagicState,
    game: GameInstanceId,
    flow: FlowId,
    before: &VecDeque<PendingTrigger>,
    after: &VecDeque<PendingTrigger>,
) -> Result<(), EventApplyError> {
    let existing = before
        .iter()
        .map(|trigger| (trigger.id, trigger))
        .collect::<BTreeMap<_, _>>();
    let mut seen = BTreeSet::new();
    let mut allocated = BTreeSet::new();
    for trigger in after {
        if !seen.insert(trigger.id) {
            return Err(EventApplyError::Precondition);
        }
        if let Some(prior) = existing.get(&trigger.id) {
            let mut expected = (*prior).clone();
            expected.placement = trigger.placement;
            if &expected != trigger
                || !matches!((prior.placement, trigger.placement),
                    (left, right) if left == right)
                    && !matches!(
                        (prior.placement, trigger.placement),
                        (
                            crate::state::TriggerPlacement::Waiting,
                            crate::state::TriggerPlacement::Ready
                        ) | (
                            crate::state::TriggerPlacement::Ready,
                            crate::state::TriggerPlacement::Ordered
                        )
                    )
            {
                return Err(EventApplyError::Precondition);
            }
        } else {
            allocated.insert(trigger.id);
        }
    }
    let mut next = state.next_trigger.0;
    for id in allocated {
        if id.0 != next {
            return Err(EventApplyError::Precondition);
        }
        next = next.checked_add(1).ok_or(EventApplyError::Precondition)?;
    }
    mutate_flow(state, game, flow, |value| {
        replace_checked(&mut value.pending_triggers, before, after)
    })?;
    state.next_trigger = TriggerId(next);
    Ok(())
}

/// Validate allocation before object insertion; mutate only after creation succeeds.
pub(super) fn copied_occurrence_cursor(
    state: &MagicState,
    object: &super::ObjectState,
) -> Result<TriggerId, EventApplyError> {
    let super::ObjectRole::StackAbility(ability) = &object.role else {
        return Ok(state.next_trigger);
    };
    if !ability.is_copy {
        return Ok(state.next_trigger);
    }
    match ability.kind {
        crate::state::StackAbilityKind::Activated => Ok(state.next_trigger),
        crate::state::StackAbilityKind::Triggered { trigger }
        | crate::state::StackAbilityKind::ReflexiveTriggered { trigger } => {
            if trigger != state.next_trigger {
                return Err(EventApplyError::Precondition);
            }
            trigger
                .0
                .checked_add(1)
                .map(TriggerId)
                .ok_or(EventApplyError::Precondition)
        }
    }
}

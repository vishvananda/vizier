//! Game-instance lifecycle reducer. Zone transfers remain ordinary zone events.

use vizier_core::EventSeq;

use super::{EventApplyError, MagicEventKind, MagicState};
use crate::state::{ExecutionState, GameInstanceId, GameInstanceState, GameInstanceStatus};

pub(super) fn apply(
    state: &mut MagicState,
    kind: &MagicEventKind,
    sequence: EventSeq,
) -> Result<(), EventApplyError> {
    match kind {
        MagicEventKind::GameInstanceCreated(instance) => create_instance(state, instance),
        MagicEventKind::GameInstanceStatusChanged {
            game,
            before,
            after,
        } => complete_instance(state, *game, before, after, sequence),
        _ => Err(EventApplyError::Precondition),
    }
}

fn create_instance(
    state: &mut MagicState,
    instance: &GameInstanceState,
) -> Result<(), EventApplyError> {
    if usize::try_from(instance.id.index()).ok() != Some(state.instances.len()) {
        return Err(EventApplyError::IdentityMismatch);
    }
    let parent = instance
        .parent
        .as_ref()
        .ok_or(EventApplyError::Precondition)?;
    let parent_game = state
        .instances
        .get(parent.game)
        .ok_or(EventApplyError::UnknownGame)?;
    if parent_game.flows.get(parent.flow).is_none()
        || !matches!(&parent_game.execution,
            ExecutionState::SuspendedBySubgame { flow, child, continuation, .. }
                if *flow == parent.flow && *child == instance.id && continuation.id == parent.continuation)
        || parent.continuation.0 == 0
        || parent.continuation.0 > state.next_transaction.0
        || parent_game.status != GameInstanceStatus::Running
        || instance.status != GameInstanceStatus::Running
        || instance.execution != ExecutionState::Ready
        || instance.players.is_empty()
        || instance
            .players
            .keys()
            .any(|player| !parent_game.players.contains_key(player))
        || instance.regions.iter().any(|(_, region)| {
            !region.loose_objects.is_empty()
                || region
                    .containers
                    .iter()
                    .any(|(_, container)| !container.objects.is_empty())
        })
    {
        return Err(EventApplyError::Precondition);
    }
    let id = state
        .instances
        .insert(instance.clone())
        .map_err(|_| EventApplyError::Arena)?;
    debug_assert_eq!(id, instance.id);
    Ok(())
}

fn complete_instance(
    state: &mut MagicState,
    game: GameInstanceId,
    before: &GameInstanceStatus,
    after: &GameInstanceStatus,
    sequence: EventSeq,
) -> Result<(), EventApplyError> {
    let instance = state
        .instances
        .get_mut(game)
        .ok_or(EventApplyError::UnknownGame)?;
    let GameInstanceStatus::Complete {
        event, outcomes, ..
    } = after
    else {
        return Err(EventApplyError::Precondition);
    };
    let players = outcomes
        .iter()
        .map(|outcome| outcome.player)
        .collect::<std::collections::BTreeSet<_>>();
    if before != &GameInstanceStatus::Running
        || &instance.status != before
        || *event != sequence
        || outcomes.len() != instance.players.len()
        || players.len() != outcomes.len()
        || players
            .iter()
            .any(|player| !instance.players.contains_key(player))
    {
        return Err(EventApplyError::Precondition);
    }
    instance.status = after.clone();
    Ok(())
}

pub(super) fn prepare_retirement(
    state: &MagicState,
    game: GameInstanceId,
    before: &GameInstanceStatus,
    event: EventSeq,
    sequence: EventSeq,
) -> Result<crate::state::game_instances::PreparedGameRetirement, EventApplyError> {
    if game == state.root_game
        || event != sequence
        || event.0 == 0
        || !matches!(before, GameInstanceStatus::Complete { .. })
        || state.instances.iter().any(|(_, child)| {
            child
                .parent
                .as_ref()
                .is_some_and(|parent| parent.game == game)
                && !matches!(child.status, GameInstanceStatus::Retired { .. })
        })
    {
        return Err(EventApplyError::Precondition);
    }
    let instance = state
        .instances
        .get(game)
        .ok_or(EventApplyError::UnknownGame)?;
    if &instance.status != before || instance.parent.is_none() {
        return Err(EventApplyError::Precondition);
    }
    state
        .instances
        .prepare_retirement(game, event)
        .ok_or(EventApplyError::Precondition)
}

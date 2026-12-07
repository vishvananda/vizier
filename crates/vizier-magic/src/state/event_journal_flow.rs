//! Capture each flow reducer's write set without copying unrelated collections.
use super::{EventApplyError, MagicState, MagicUndo, knowledge_undo};
use crate::state::{FlowId, GameFlowState, GameInstanceId};
use vizier_core::Undo;

fn field_undo<T: 'static>(
    state: &MagicState,
    game: GameInstanceId,
    flow: FlowId,
    capture: impl FnOnce(&GameFlowState) -> T,
    restore: impl FnOnce(&mut GameFlowState, T) + 'static,
) -> Result<MagicUndo, EventApplyError> {
    let before = capture(
        state
            .instances
            .get(game)
            .and_then(|instance| instance.flows.get(flow))
            .ok_or(EventApplyError::UnknownFlow)?,
    );
    Ok(MagicUndo(Box::new(move |state| {
        let flow = state
            .instances
            .get_mut(game)
            .and_then(|instance| instance.flows.get_mut(flow))
            .expect("journaled flow remains present");
        restore(flow, before);
    })))
}

pub(super) fn priority_undo(
    state: &MagicState,
    game: GameInstanceId,
    flow: FlowId,
) -> Result<MagicUndo, EventApplyError> {
    field_undo(
        state,
        game,
        flow,
        |value| value.priority.clone(),
        |value, before| value.priority = before,
    )
}

pub(super) fn combat_undo(
    state: &MagicState,
    game: GameInstanceId,
    flow: FlowId,
) -> Result<MagicUndo, EventApplyError> {
    field_undo(
        state,
        game,
        flow,
        |value| value.combat.clone(),
        |value, before| value.combat = before,
    )
}

pub(super) fn resolving_undo(
    state: &MagicState,
    game: GameInstanceId,
    flow: FlowId,
) -> Result<MagicUndo, EventApplyError> {
    // The reducer accepts an incarnation ID, but the prior reference can be
    // last-known information for an object that left the stack. Save that
    // reference from state instead of reconstructing it from the event.
    field_undo(
        state,
        game,
        flow,
        |value| value.stack.clone(),
        |value, before| value.stack = before,
    )
}

pub(super) fn status_undo(
    state: &MagicState,
    game: GameInstanceId,
    flow: FlowId,
) -> Result<MagicUndo, EventApplyError> {
    field_undo(
        state,
        game,
        flow,
        |value| value.status.clone(),
        |value, before| value.status = before,
    )
}

pub(super) fn turn_undo(
    state: &MagicState,
    game: GameInstanceId,
    flow: FlowId,
) -> Result<MagicUndo, EventApplyError> {
    let turn = field_undo(
        state,
        game,
        flow,
        |value| value.turn.clone(),
        |value, before| value.turn = before,
    )?;
    // Turn replacement also expires Forecast knowledge, outside the flow.
    let knowledge = knowledge_undo(state, game)?;
    Ok(MagicUndo(Box::new(move |state| {
        turn.undo(state);
        knowledge.undo(state);
    })))
}

pub(super) fn pending_triggers_undo(
    state: &MagicState,
    game: GameInstanceId,
    flow: FlowId,
) -> Result<MagicUndo, EventApplyError> {
    let pending = field_undo(
        state,
        game,
        flow,
        |value| value.pending_triggers.clone(),
        |value, before| value.pending_triggers = before,
    )?;
    let next_trigger = state.next_trigger;
    Ok(MagicUndo(Box::new(move |state| {
        pending.undo(state);
        state.next_trigger = next_trigger;
    })))
}

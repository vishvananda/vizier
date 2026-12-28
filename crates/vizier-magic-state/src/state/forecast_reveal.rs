//! Forget a forecast reveal when its upkeep ends, including an additional upkeep.
use super::{
    Duration, FlowId, GameInstanceId, MagicState, ObjectReference, StepKind, TurnIdRef,
    TurnMachineState, ZoneKind,
};

/// The reveal lasts while this hand incarnation stays in the scoped upkeep.
pub(super) fn active(state: &MagicState, source: &ObjectReference, scope: &TurnIdRef) -> bool {
    let ObjectReference::Live(source) = source else {
        return false;
    };
    state.objects().get(*source).is_some_and(|object| {
        object.game == scope.game
            && state.instances.get(scope.game).is_some_and(|game| {
                game.regions
                    .get(object.location.region)
                    .is_some_and(|region| region.kind == ZoneKind::Hand)
                    && game.flows.get(scope.flow).is_some_and(|flow| {
                        flow.turn.turn == scope.turn && flow.turn.step == Some(StepKind::Upkeep)
                    })
            })
    })
}

pub(super) fn expire(
    state: &mut MagicState,
    game: GameInstanceId,
    flow: FlowId,
    before: &TurnMachineState,
    turn: &TurnMachineState,
) {
    let Some(instance) = state.instances.get_mut(game) else {
        return;
    };
    for knowledge in instance.knowledge.viewers.values_mut() {
        knowledge.object_grants.retain(|grant| {
            if let Duration::ForecastReveal { scope, .. } = &grant.duration {
                scope.game != game
                    || scope.flow != flow
                    || (scope.turn == turn.turn
                        && turn.step == Some(StepKind::Upkeep)
                        && before.step_ordinal == turn.step_ordinal)
            } else {
                true
            }
        });
    }
}

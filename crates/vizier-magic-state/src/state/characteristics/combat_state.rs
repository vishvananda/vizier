use vizier_core::ObjectId;

use super::MagicState;

pub(super) fn object_is_blocking(state: &MagicState, object: ObjectId) -> bool {
    state
        .objects()
        .get(object)
        .and_then(|object| state.instances.get(object.game))
        .is_some_and(|game| {
            game.flows
                .iter()
                .filter_map(|(_, flow)| flow.combat.as_ref())
                .any(|combat| combat.blockers.iter().any(|entry| entry.blocker == object))
        })
}

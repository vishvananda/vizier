//! Current attacking membership across the object's game flows.
use super::{MagicState, ObjectId};

pub(super) fn object_is_attacking(state: &MagicState, object: ObjectId) -> bool {
    state
        .objects()
        .get(object)
        .and_then(|object| state.instances.get(object.game))
        .is_some_and(|game| {
            game.flows
                .iter()
                .filter_map(|(_, flow)| flow.combat.as_ref())
                .any(|combat| {
                    combat
                        .attackers
                        .iter()
                        .any(|entry| entry.attacker == object)
                })
        })
}

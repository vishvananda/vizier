//! Current attacking membership across the object's game flows.
use super::{MagicState, ObjectId};

pub(super) fn object_is_attacking(state: &MagicState, object: ObjectId) -> bool {
    attacking_where(state, object, |_| true)
}

/// Read the defender as it is now (rules 508.4 and 508.5). The defending
/// player of a planeswalker or battle is not the object being attacked.
pub(super) fn attacking_player(
    state: &MagicState,
    object: ObjectId,
    player: vizier_core::PlayerId,
) -> bool {
    attacking_where(state, object, |entry| {
        entry.current_defender == Some(crate::state::DefenderRef::Player(player))
    })
}

fn attacking_where(
    state: &MagicState,
    object: ObjectId,
    accepts: impl Fn(&crate::state::AttackerAssignment) -> bool,
) -> bool {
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
                        .any(|entry| entry.attacker == object && accepts(entry))
                })
        })
}

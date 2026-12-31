//! Expire timed object and player facts against a boundary and preceding planned changes.
use super::{MagicEngine, boundary::BoundaryTransition};
use crate::state::MagicEventKind;
use vizier_core::ObjectId;
use vizier_engine::designation_expiration::expired_designations;

pub(super) fn append(
    engine: &MagicEngine,
    transition: &BoundaryTransition,
    mutations: &mut Vec<MagicEventKind>,
) {
    let reference = crate::state::verifying_memos().then(|| {
        let mut reference = mutations.clone();
        append_for_objects(
            engine,
            transition,
            &mut reference,
            engine.state.active_objects().map(|(id, _)| id),
        );
        reference
    });
    let mut objects = engine
        .state
        .objects_with_designations_in(engine.state.active_game_id());
    // Earlier planned changes may designate an otherwise unmarked object.
    // Preserve the complete arena scan's order and active-game membership.
    objects.extend(mutations.iter().filter_map(|change| match change {
        MagicEventKind::ObjectDesignationsChanged { object, .. }
        | MagicEventKind::RoomDoorsUnlocked { room: object, .. } => Some(*object),
        _ => None,
    }));
    objects.sort_unstable();
    objects.dedup();
    append_for_objects(engine, transition, mutations, objects);
    if let Some(reference) = reference {
        assert_eq!(*mutations, reference, "indexed designation expiration");
    }
}

fn append_for_objects(
    engine: &MagicEngine,
    transition: &BoundaryTransition,
    mutations: &mut Vec<MagicEventKind>,
    objects: impl IntoIterator<Item = ObjectId>,
) {
    for object in objects {
        let Some(state) = engine.state.active_object(object) else {
            continue;
        };
        let before = mutations
            .iter()
            .rev()
            .find_map(|change| match change {
                MagicEventKind::ObjectDesignationsChanged {
                    object: changed,
                    after,
                    ..
                } if *changed == object => Some(after.as_slice()),
                _ => None,
            })
            .unwrap_or(&state.designations);
        if let Some(after) = expired_designations(before, |designation| {
            transition.expires_duration(
                &designation.duration,
                engine.state.active_game_id(),
                engine.active_flow_id(),
            )
        }) {
            mutations.push(MagicEventKind::ObjectDesignationsChanged {
                object,
                before: before.to_vec().into(),
                after: after.into(),
            });
        }
    }
    for player in engine.state.active_instance().players.values() {
        let before = mutations
            .iter()
            .rev()
            .find_map(|change| match change {
                MagicEventKind::PlayerDesignationsChanged {
                    player: changed,
                    after,
                    ..
                } if *changed == player.id => Some(after.as_slice()),
                _ => None,
            })
            .unwrap_or(&player.designations);
        if let Some(after) = expired_designations(before, |designation| {
            transition.expires_duration(
                &designation.duration,
                engine.state.active_game_id(),
                engine.active_flow_id(),
            )
        }) {
            mutations.push(MagicEventKind::PlayerDesignationsChanged {
                game: engine.state.active_game_id(),
                player: player.id,
                before: before.to_vec(),
                after,
            });
        }
    }
}

#[cfg(test)]
#[path = "designation_expiration_tests.rs"]
mod tests;

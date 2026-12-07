//! State-based world rule (CR 704.5k). The World supertype is a characteristic,
//! so the caller supplies the currently derived battlefield permanents.

use vizier_core::ObjectId;

use crate::state::{
    MagicState, ObjectRole, RegionPlacement, Timestamp, ZoneChangeRequest, ZoneKind,
};

use super::query::{location, owner};

pub(super) fn worlds_to_retire<I: Copy, T: Copy + Ord>(worlds: &[(I, T)]) -> Vec<I> {
    let Some(latest) = worlds.iter().map(|(_, timestamp)| *timestamp).max() else {
        return Vec::new();
    };
    let tied_latest = worlds
        .iter()
        .filter(|(_, timestamp)| *timestamp == latest)
        .count()
        > 1;
    worlds
        .iter()
        .filter_map(|(object, timestamp)| (*timestamp < latest || tied_latest).then_some(*object))
        .collect()
}

pub(super) fn append_requests(
    state: &MagicState,
    worlds: &[(ObjectId, Timestamp)],
    requests: &mut Vec<ZoneChangeRequest>,
) {
    for object in worlds_to_retire(worlds) {
        if requests.iter().any(|request| request.object == object) {
            continue;
        }
        let Some(object_owner) = owner(state, object) else {
            continue;
        };
        requests.push(ZoneChangeRequest::move_to(
            object,
            state.active_game_id(),
            location(state, ZoneKind::Graveyard, Some(object_owner)),
            RegionPlacement::Top,
            ObjectRole::ZoneCard,
        ));
    }
}

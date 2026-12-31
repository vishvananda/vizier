//! A live static permission changes only a land play's admissible origin.
use super::MagicEngine;
use crate::state::ZoneKind;
use vizier_content_magic::StaticLandPlayPermission;
use vizier_core::{ObjectId, PlayerId};

pub(super) fn allows(engine: &MagicEngine, player: PlayerId, object: ObjectId) -> bool {
    let observer_free = engine.rules_query().has_observer_free_battlefield();
    if observer_free && !crate::state::verifying_memos() {
        return false;
    }
    let allowed = engine.object_in_player_region(object, ZoneKind::Graveyard, player)
        && (engine
            .live_land_play_permissions(player)
            .contains(&StaticLandPlayPermission::FromGraveyard)
            || super::play_permission::land(
                engine,
                player,
                object,
                vizier_rules::PlayZone::Graveyard,
            ));
    if observer_free && crate::state::verifying_memos() {
        assert!(
            !allowed,
            "observer-free battlefield should never grant graveyard land play permission"
        );
    }
    allowed
}

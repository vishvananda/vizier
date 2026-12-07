use vizier_content_magic::{AbilityZone, CardTypeId};
use vizier_core::PlayerId;

use super::RulesQuery;
use crate::state::TargetRef;

pub(super) fn matches(
    engine: RulesQuery<'_>,
    target: &TargetRef,
    (zone, card_types): (AbilityZone, &[CardTypeId]),
    target_player: Option<PlayerId>,
) -> bool {
    match target {
        TargetRef::Object(object) => target_player.map_or_else(
            || super::zone_card_matches(engine, zone, card_types, *object),
            |player| super::zone_card_matches_for_player(engine, zone, card_types, *object, player),
        ),
        TargetRef::Player(_) | TargetRef::Team(_) => false,
    }
}

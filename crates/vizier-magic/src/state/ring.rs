//! The Ring's two player designations (rules 701.54a-e). The count of the
//! temptations and the Ring-bearer are public. The player keeps both, so a
//! read visits the players of the game and no objects.
//!
//! Work: linear in the players of the game.
#![forbid(clippy::wildcard_enum_match_arm)]

use vizier_core::ObjectId;

use super::{
    DesignationKindId, DesignationState, GameInstanceId, MagicState, ObjectReference, RuleTag,
    TypedValue,
};

pub(crate) const RULE: RuleTag = RuleTag(70_154);
/// How many times the Ring has tempted the player.
pub(crate) const TEMPTATIONS: DesignationKindId = DesignationKindId(40);
/// The creature that the player chose last and still controls.
pub(crate) const BEARER: DesignationKindId = DesignationKindId(41);

pub(crate) fn temptations(designations: &[DesignationState]) -> i64 {
    designations
        .iter()
        .find_map(|record| {
            if let TypedValue::Integer(count) = &record.value
                && record.kind == TEMPTATIONS
            {
                Some(count.get())
            } else {
                None
            }
        })
        .unwrap_or(0)
}

/// The designated creature. `game::ring::after_event` removes the designation
/// as soon as another player controls the creature or it leaves.
pub(crate) fn bearer(designations: &[DesignationState]) -> Option<ObjectId> {
    designations.iter().find_map(|record| {
        if let TypedValue::Object(ObjectReference::Live(object)) = &record.value
            && record.kind == BEARER
        {
            Some(*object)
        } else {
            None
        }
    })
}

pub(crate) fn is_ring_bearer(state: &MagicState, game: GameInstanceId, object: ObjectId) -> bool {
    state.instances.get(game).is_some_and(|instance| {
        instance
            .players
            .iter()
            .any(|(_, player)| bearer(&player.designations) == Some(object))
    })
}

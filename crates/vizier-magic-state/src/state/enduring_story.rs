//! Storied's player designation persists independently of any permanent (CR 702.195).
use super::{GameInstanceId, MagicState, RuleTag, TypedValue};
use vizier_core::PlayerId;

pub use super::ENDURING_STORY_DESIGNATION as DESIGNATION;
pub const RULE: RuleTag = RuleTag(702_195);

pub fn has_story(state: &MagicState, game: GameInstanceId, player: PlayerId) -> bool {
    state
        .instances
        .get(game)
        .and_then(|instance| instance.players.get(&player))
        .is_some_and(|player| {
            player
                .designations
                .iter()
                .any(|record| record.kind == DESIGNATION && record.value == TypedValue::Bool(true))
        })
}

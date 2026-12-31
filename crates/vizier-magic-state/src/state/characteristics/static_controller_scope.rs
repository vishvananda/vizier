use vizier_content_magic::StaticControllerScope;
use vizier_core::{ObjectId, PlayerId};

use crate::state::{MagicState, RelationEndpoint, RelationKind};

pub(super) fn matches(
    state: &MagicState,
    scope: StaticControllerScope,
    source: ObjectId,
    source_controller: PlayerId,
    target_controller: Option<PlayerId>,
) -> bool {
    match scope {
        StaticControllerScope::Any => true,
        StaticControllerScope::SourceController => target_controller == Some(source_controller),
        StaticControllerScope::OpponentOfSourceController => {
            crate::state::note_read(crate::state::MemoReads::PLAYER_STATE);
            target_controller
                .and_then(|controller| {
                    state.objects().get(source).and_then(|source| {
                        state
                            .instances
                            .get(source.game)
                            .map(|game| (game, controller))
                    })
                })
                .is_some_and(|(game, controller)| {
                    crate::state::players_are_opponents(game, source_controller, controller)
                })
        }
        StaticControllerScope::EnchantedPlayer => {
            state.relations().iter().any(|(_, relation)| {
                relation.kind == RelationKind::Attachment
                    && relation.from == RelationEndpoint::Object(source)
                    && matches!(relation.to, RelationEndpoint::Player(player) if target_controller == Some(player))
            })
        }
    }
}

//! Command metadata shared by checkpoint test drivers.
use crate::{MagicCommandMeta, MagicEngine};
use vizier_core::{ActorId, ClientCommandId, MatchId, PlayerId};

pub(super) fn meta(engine: &MagicEngine, command_id: u64) -> MagicCommandMeta {
    player_meta(engine, PlayerId(1), command_id)
}

pub(super) fn player_meta(
    engine: &MagicEngine,
    player: PlayerId,
    command_id: u64,
) -> MagicCommandMeta {
    MagicCommandMeta {
        match_id: MatchId([6; 16]),
        command_id: ClientCommandId(command_id),
        actor: ActorId(100 + u64::from(player.0)),
        player,
        base_revision: engine.state().revision(),
        origin: vizier_magic::CommandOrigin::Player,
    }
}

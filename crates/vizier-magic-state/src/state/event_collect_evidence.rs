//! A collection is an event, with no persistent quantity to reduce.
use super::{EventApplyError, MagicEventKind, MagicState};

pub(super) fn validate(state: &MagicState, kind: &MagicEventKind) -> Result<(), EventApplyError> {
    let MagicEventKind::EvidenceCollected { game, player, .. } = kind else {
        unreachable!("collection event reducer dispatch");
    };
    state
        .instances
        .get(*game)
        .and_then(|instance| instance.players.get(player))
        .ok_or(EventApplyError::UnknownPlayer)?;
    Ok(())
}

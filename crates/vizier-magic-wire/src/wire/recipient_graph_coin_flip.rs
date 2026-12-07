//! Recipient-visible repeated coin-flip decision.

use vizier_core::PlayerId;
use vizier_magic::{AnalysisHandle, SemanticPendingCoinFlip};

use super::{Wired, nonzero, proto};

pub(super) fn encode(value: &SemanticPendingCoinFlip) -> proto::PendingCoinFlip {
    proto::PendingCoinFlip {
        spell: value.spell.0,
        command_player: value.command_player.0,
        decision_player: value.decision_player.0,
        controller: value.controller.0,
        target: value.target.0,
        stake: value.stake,
    }
}

pub(super) fn decode(value: proto::PendingCoinFlip) -> Wired<SemanticPendingCoinFlip> {
    Ok(SemanticPendingCoinFlip {
        spell: AnalysisHandle(nonzero(value.spell, "graph.pending_coin_flip.spell")?),
        command_player: PlayerId(value.command_player),
        decision_player: PlayerId(value.decision_player),
        controller: PlayerId(value.controller),
        target: PlayerId(value.target),
        stake: value.stake,
    })
}

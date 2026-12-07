//! Chooser-only opening-hand bottom continuation.

use vizier_core::PlayerId;
use vizier_magic::{AnalysisHandle, SemanticPendingOpeningBottom};

use super::{Wired, nonzero, proto};

pub(super) fn encode(value: &SemanticPendingOpeningBottom) -> proto::PendingOpeningBottom {
    proto::PendingOpeningBottom {
        command_player: value.command_player.0,
        decision_player: value.decision_player.0,
        count: value.count,
        begins_on_battlefield: value.begins_on_battlefield,
        candidates: value.candidates.iter().map(|handle| handle.0).collect(),
    }
}

pub(super) fn decode(value: proto::PendingOpeningBottom) -> Wired<SemanticPendingOpeningBottom> {
    Ok(SemanticPendingOpeningBottom {
        command_player: PlayerId(value.command_player),
        decision_player: PlayerId(value.decision_player),
        count: value.count,
        begins_on_battlefield: value.begins_on_battlefield,
        candidates: value
            .candidates
            .into_iter()
            .map(|handle| {
                nonzero(handle, "graph.pending_opening_bottom.candidates").map(AnalysisHandle)
            })
            .collect::<Wired<_>>()?,
    })
}

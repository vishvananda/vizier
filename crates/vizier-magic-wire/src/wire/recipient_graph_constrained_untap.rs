//! Recipient-bound constrained untap and prior public turn replacements.

use vizier_core::PlayerId;
use vizier_magic::{AnalysisHandle, SemanticPendingConstrainedUntap};

use super::super::object_group::{decode_prior, encode_prior};
use super::super::{WireError, WireErrorKind};
use super::{Wired, encode_turn_replacements, nonzero, proto, semantic_turn_replacements};

pub(crate) fn encode_pending_constrained_untap(
    value: &SemanticPendingConstrainedUntap,
) -> proto::PendingConstrainedUntap {
    proto::PendingConstrainedUntap {
        command_player: value.command_player.0,
        decision_player: value.decision_player.0,
        source: value.source.0,
        candidates: value.candidates.iter().map(|handle| handle.0).collect(),
        chosen: value.chosen.iter().map(|handle| handle.0).collect(),
        turn_replacements: encode_turn_replacements(&value.turn_replacements),
        prior_cleanup: value.prior_cleanup.iter().map(encode_prior).collect(),
        hidden_cleanup_discard_count: value.hidden_cleanup_discard_count,
    }
}

pub(crate) fn semantic_pending_constrained_untap(
    value: proto::PendingConstrainedUntap,
) -> Wired<SemanticPendingConstrainedUntap> {
    if value.prior_cleanup.len() > 1 {
        return Err(WireError::new(
            WireErrorKind::OutOfRange,
            "graph.pending_constrained_untap.prior_cleanup",
        ));
    }
    Ok(SemanticPendingConstrainedUntap {
        command_player: PlayerId(value.command_player),
        decision_player: PlayerId(value.decision_player),
        source: AnalysisHandle(nonzero(
            value.source,
            "graph.pending_constrained_untap.source",
        )?),
        candidates: value
            .candidates
            .into_iter()
            .map(|handle| {
                nonzero(handle, "graph.pending_constrained_untap.candidates").map(AnalysisHandle)
            })
            .collect::<Wired<_>>()?,
        chosen: value
            .chosen
            .into_iter()
            .map(|handle| {
                nonzero(handle, "graph.pending_constrained_untap.chosen").map(AnalysisHandle)
            })
            .collect::<Wired<_>>()?,
        turn_replacements: semantic_turn_replacements(
            value.turn_replacements,
            "graph.pending_constrained_untap.turn_replacements",
        )?,
        prior_cleanup: value
            .prior_cleanup
            .into_iter()
            .map(|prior| decode_prior(prior, "graph.pending_constrained_untap.prior_cleanup"))
            .collect::<Wired<_>>()?,
        hidden_cleanup_discard_count: value.hidden_cleanup_discard_count,
    })
}

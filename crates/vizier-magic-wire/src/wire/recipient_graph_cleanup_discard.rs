//! Chooser-only hand-size discard in the recipient graph.

use std::collections::BTreeSet;

use vizier_core::PlayerId;
use vizier_magic::{AnalysisHandle, SemanticPendingCleanupDiscard};

use super::{WireError, WireErrorKind, Wired, nonzero, proto};

fn validate(count: u32, candidates: &[u64]) -> Wired<()> {
    if count == 0
        || count as usize > candidates.len()
        || candidates.len() > vizier_magic::MAX_ENUMERATED_OBJECT_CANDIDATES
    {
        return Err(WireError::new(
            WireErrorKind::OutOfRange,
            "graph.pending_cleanup_discard.count",
        ));
    }
    let mut unique = BTreeSet::new();
    for candidate in candidates {
        nonzero(*candidate, "graph.pending_cleanup_discard.candidates")?;
        if !unique.insert(*candidate) {
            return Err(WireError::new(
                WireErrorKind::InvalidDomain,
                "graph.pending_cleanup_discard.candidates",
            ));
        }
    }
    if candidates.windows(2).any(|pair| pair[0] >= pair[1]) {
        return Err(WireError::new(
            WireErrorKind::InvalidDomain,
            "graph.pending_cleanup_discard.candidates",
        ));
    }
    Ok(())
}

pub(super) fn encode(value: &SemanticPendingCleanupDiscard) -> Wired<proto::PendingCleanupDiscard> {
    let candidates = value
        .candidates
        .iter()
        .map(|handle| handle.0)
        .collect::<Vec<_>>();
    validate(value.count, &candidates)?;
    Ok(proto::PendingCleanupDiscard {
        command_player: value.command_player.0,
        decision_player: value.decision_player.0,
        count: value.count,
        candidates,
    })
}

pub(super) fn decode(value: proto::PendingCleanupDiscard) -> Wired<SemanticPendingCleanupDiscard> {
    validate(value.count, &value.candidates)?;
    Ok(SemanticPendingCleanupDiscard {
        command_player: PlayerId(value.command_player),
        decision_player: PlayerId(value.decision_player),
        count: value.count,
        candidates: value.candidates.into_iter().map(AnalysisHandle).collect(),
    })
}

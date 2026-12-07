//! Chooser-scoped tap/untap continuation in a recipient graph.

use vizier_core::PlayerId;
use vizier_magic::{AnalysisHandle, SemanticPendingSubject, SemanticPendingTapState};

use super::{Wired, encode_pending_subject, invalid, nonzero, proto, semantic_pending_subject};

pub(super) fn encode_pending_tap_state(
    value: &SemanticPendingTapState,
) -> Wired<proto::PendingTapState> {
    let (subject, subject_kind, ordinal) = encode_pending_subject(value.subject);
    if ordinal.is_some() || !matches!(subject_kind, 2 | 3) {
        return Err(invalid("graph.pending_tap_state.subject"));
    }
    Ok(proto::PendingTapState {
        subject,
        subject_kind,
        command_player: value.command_player.0,
        decision_player: value.decision_player.0,
        target: value.target.0,
    })
}

pub(super) fn semantic_pending_tap_state(
    value: proto::PendingTapState,
) -> Wired<SemanticPendingTapState> {
    let subject = semantic_pending_subject(
        value.subject,
        value.subject_kind,
        None,
        "graph.pending_tap_state.subject",
    )?;
    if !matches!(
        subject,
        SemanticPendingSubject::ResolutionSpell(_) | SemanticPendingSubject::ResolutionAbility(_)
    ) {
        return Err(invalid("graph.pending_tap_state.subject"));
    }
    Ok(SemanticPendingTapState {
        subject,
        command_player: PlayerId(value.command_player),
        decision_player: PlayerId(value.decision_player),
        target: AnalysisHandle(nonzero(value.target, "graph.pending_tap_state.target")?),
    })
}

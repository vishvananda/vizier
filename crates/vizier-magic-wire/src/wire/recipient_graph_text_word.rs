//! The chooser-scoped text-word continuation in a recipient graph.

use vizier_core::PlayerId;
use vizier_magic::{AnalysisHandle, SemanticPendingSubject, SemanticPendingTextWord};

use super::{
    Wired, decode_text_word_domain, encode_pending_subject, encode_text_word_domain, invalid,
    nonzero, proto, semantic_pending_subject,
};

pub(super) fn encode_pending_text_word(
    value: &SemanticPendingTextWord,
) -> Wired<proto::PendingTextWord> {
    let (subject, subject_kind, ordinal) = encode_pending_subject(value.subject);
    if ordinal.is_some() || !matches!(subject_kind, 2 | 3) {
        return Err(invalid("graph.pending_text_word.subject"));
    }
    Ok(proto::PendingTextWord {
        subject,
        subject_kind,
        command_player: value.command_player.0,
        decision_player: value.decision_player.0,
        target: value.target.0,
        domain: encode_text_word_domain(value.domain),
    })
}

pub(super) fn semantic_pending_text_word(
    value: proto::PendingTextWord,
) -> Wired<SemanticPendingTextWord> {
    let subject = semantic_pending_subject(
        value.subject,
        value.subject_kind,
        None,
        "graph.pending_text_word.subject",
    )?;
    if !matches!(
        subject,
        SemanticPendingSubject::ResolutionSpell(_) | SemanticPendingSubject::ResolutionAbility(_)
    ) {
        return Err(invalid("graph.pending_text_word.subject"));
    }
    Ok(SemanticPendingTextWord {
        subject,
        command_player: PlayerId(value.command_player),
        decision_player: PlayerId(value.decision_player),
        target: AnalysisHandle(nonzero(value.target, "graph.pending_text_word.target")?),
        domain: decode_text_word_domain(value.domain, "graph.pending_text_word.domain")?,
    })
}

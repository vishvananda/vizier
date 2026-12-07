//! Recipient pile progress using graph-local handles.
#![forbid(clippy::wildcard_enum_match_arm)]

use super::{Wired, encode_pending_subject, invalid, nonzero, proto, semantic_pending_subject};
use crate::wire::library_piles::{decode_progress, encode_progress};
use vizier_core::PlayerId;
use vizier_magic::state::PublicLibraryPilePhase;
use vizier_magic::{AnalysisHandle, SemanticPendingPublicLibraryPiles, SemanticPendingSubject};
use vizier_rules::library_pile_action::MAX_CARDS;

fn check(value: &SemanticPendingPublicLibraryPiles) -> Wired<()> {
    if !matches!(
        value.subject,
        SemanticPendingSubject::ResolutionSpell(_) | SemanticPendingSubject::ResolutionAbility(_)
    ) || value.phase == PublicLibraryPilePhase::Reveal
        || value
            .window
            .iter()
            .enumerate()
            .any(|(index, handle)| handle.0 == 0 || value.window[..index].contains(handle))
    {
        return Err(invalid("graph.pending_public_library_piles"));
    }
    Ok(())
}

pub(super) fn encode(
    value: &SemanticPendingPublicLibraryPiles,
) -> Wired<proto::PendingPublicLibraryPiles> {
    let progress = encode_progress(value.phase);
    decode_progress(progress, value.window.len(), MAX_CARDS)?;
    check(value)?;
    let (subject, subject_kind, _) = encode_pending_subject(value.subject);
    Ok(proto::PendingPublicLibraryPiles {
        subject,
        subject_kind,
        command_player: value.command_player.0,
        decision_player: value.decision_player.0,
        controller: value.controller.0,
        opponent_separates: value.opponent_separates,
        window: value.window.iter().map(|card| card.0).collect(),
        progress: Some(progress),
    })
}

pub(super) fn decode(
    value: proto::PendingPublicLibraryPiles,
) -> Wired<SemanticPendingPublicLibraryPiles> {
    let phase = decode_progress(
        value
            .progress
            .ok_or_else(|| invalid("graph.pending_public_library_piles.progress"))?,
        value.window.len(),
        MAX_CARDS,
    )?;
    let result = SemanticPendingPublicLibraryPiles {
        subject: semantic_pending_subject(
            value.subject,
            value.subject_kind,
            None,
            "graph.pending_public_library_piles.subject",
        )?,
        command_player: PlayerId(value.command_player),
        decision_player: PlayerId(value.decision_player),
        controller: PlayerId(value.controller),
        opponent_separates: value.opponent_separates,
        window: value
            .window
            .into_iter()
            .map(|handle| {
                Ok(AnalysisHandle(nonzero(
                    handle,
                    "graph.pending_public_library_piles.window",
                )?))
            })
            .collect::<Wired<_>>()?,
        phase,
    };
    check(&result)?;
    Ok(result)
}

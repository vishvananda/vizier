#![forbid(clippy::wildcard_enum_match_arm)]
//! Chooser-only mixed selection with a bounded production continuation.
use super::{Wired, encode_pending_subject, invalid, nonzero, proto, semantic_pending_subject};
use vizier_core::PlayerId;
use vizier_magic::{AnalysisHandle, SemanticPendingProliferate, SemanticPendingSubject};
use vizier_protocol::MAXIMUM_PLAYER_VIEW_PARTICIPANTS;

pub(super) fn encode(value: &SemanticPendingProliferate) -> Wired<proto::PendingProliferate> {
    if value.remaining <= 0
        || value.completed < 0
        || value.remaining.checked_add(value.completed).is_none()
    {
        return Err(invalid("graph.pending_proliferate.progress"));
    }
    if value
        .mode_position
        .is_some_and(|position| position == 0 || position > 64)
    {
        return Err(invalid("graph.pending_proliferate.mode_position"));
    }
    let (subject, subject_kind, ordinal) = encode_pending_subject(value.subject);
    if ordinal.is_some() || !matches!(subject_kind, 2 | 3) {
        return Err(invalid("graph.pending_proliferate.subject"));
    }
    Ok(proto::PendingProliferate {
        mode_position: value.mode_position,
        subject,
        subject_kind,
        command_player: value.command_player.0,
        decision_player: value.decision_player.0,
        objects: value.objects.iter().map(|h| h.0).collect(),
        players: value.players.iter().map(|p| p.0).collect(),
        remaining: value.remaining,
        completed: value.completed,
    })
}

pub(super) fn decode(value: proto::PendingProliferate) -> Wired<SemanticPendingProliferate> {
    if value.remaining <= 0
        || value.completed < 0
        || value.remaining.checked_add(value.completed).is_none()
    {
        return Err(invalid("graph.pending_proliferate.progress"));
    }
    if value
        .mode_position
        .is_some_and(|position| position == 0 || position > 64)
    {
        return Err(invalid("graph.pending_proliferate.mode_position"));
    }
    let subject = semantic_pending_subject(
        value.subject,
        value.subject_kind,
        None,
        "graph.pending_proliferate.subject",
    )?;
    if !matches!(
        subject,
        SemanticPendingSubject::ResolutionSpell(_) | SemanticPendingSubject::ResolutionAbility(_)
    )
        || value.objects.len() > vizier_magic::MAX_ENUMERATED_OBJECT_CANDIDATES
        || value.players.len() > MAXIMUM_PLAYER_VIEW_PARTICIPANTS
        || value.command_player == 0
        || value.decision_player == 0
        || value
            .objects
            .iter()
            .collect::<std::collections::BTreeSet<_>>()
            .len()
            != value.objects.len()
        || value
            .players
            .iter()
            .collect::<std::collections::BTreeSet<_>>()
            .len()
            != value.players.len()
        || value.players.contains(&0)
    {
        return Err(invalid("graph.pending_proliferate"));
    }
    Ok(SemanticPendingProliferate {
        mode_position: value.mode_position,
        subject,
        command_player: PlayerId(value.command_player),
        decision_player: PlayerId(value.decision_player),
        objects: value
            .objects
            .into_iter()
            .map(|h| nonzero(h, "graph.pending_proliferate.object").map(AnalysisHandle))
            .collect::<Wired<_>>()?,
        players: value.players.into_iter().map(PlayerId).collect(),
        remaining: value.remaining,
        completed: value.completed,
    })
}

#[cfg(test)]
pub(super) mod tests {
    use super::*;
    pub(in crate::wire) fn modal_proliferate_position_round_trips_and_refuses_invalid_positions() {
        let original = SemanticPendingProliferate {
            mode_position: Some(2),
            subject: SemanticPendingSubject::ResolutionSpell(AnalysisHandle(1)),
            command_player: PlayerId(1),
            decision_player: PlayerId(1),
            objects: vec![AnalysisHandle(3)],
            players: vec![PlayerId(2)],
            remaining: 1,
            completed: 1,
        };
        let message = encode(&original).unwrap();
        assert_eq!(decode(message.clone()).unwrap(), original);
        for completed in [-1, i64::MAX] {
            let mut invalid_message = message.clone();
            invalid_message.completed = completed;
            assert!(decode(invalid_message).is_err());
            let mut invalid_value = original.clone();
            invalid_value.completed = completed;
            assert!(encode(&invalid_value).is_err());
        }
        for position in [0, 65] {
            let mut invalid_message = message.clone();
            invalid_message.mode_position = Some(position);
            assert!(decode(invalid_message).is_err());
            let mut invalid_value = original.clone();
            invalid_value.mode_position = Some(position);
            assert!(encode(&invalid_value).is_err());
        }
    }
}

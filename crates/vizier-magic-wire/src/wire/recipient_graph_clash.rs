//! Recipient clash progress with checked subject and graph-local top handles.
#![forbid(clippy::wildcard_enum_match_arm)]

use super::{Wired, encode_pending_subject, invalid, nonzero, proto, semantic_pending_subject};
use vizier_core::PlayerId;
use vizier_magic::{
    AnalysisHandle, SemanticClashCard, SemanticPendingClash, SemanticPendingSubject,
};

fn check(value: &SemanticPendingClash) -> Wired<()> {
    if !matches!(
        value.subject,
        SemanticPendingSubject::ResolutionSpell(_) | SemanticPendingSubject::ResolutionAbility(_)
    ) || value.cards.len() > 2
        || (value.opponent.is_none() && !value.cards.is_empty())
        || (value.controller_won.is_some() && (value.opponent.is_none() || value.cards.len() > 1))
        || value.cards.windows(2).any(|pair| {
            pair[0].player == pair[1].player
                || pair[0].handle == pair[1].handle
                || (pair[0].bottom.is_none() && pair[1].bottom.is_some())
        })
    {
        return Err(invalid("graph.pending_clash"));
    }
    Ok(())
}

pub(super) fn encode(value: &SemanticPendingClash) -> Wired<proto::PendingClash> {
    check(value)?;
    let (subject, subject_kind, _) = encode_pending_subject(value.subject);
    Ok(proto::PendingClash {
        subject,
        subject_kind,
        command_player: value.command_player.0,
        decision_player: value.decision_player.0,
        controller: value.controller.0,
        opponent: value.opponent.map(|player| player.0),
        opponents: value.opponents.iter().map(|player| player.0).collect(),
        cards: value
            .cards
            .iter()
            .map(|card| proto::ClashCard {
                player: card.player.0,
                handle: card.handle.0,
                bottom: card.bottom,
            })
            .collect(),
        controller_won: value.controller_won,
    })
}

pub(super) fn decode(value: proto::PendingClash) -> Wired<SemanticPendingClash> {
    let result = SemanticPendingClash {
        subject: semantic_pending_subject(
            value.subject,
            value.subject_kind,
            None,
            "graph.pending_clash.subject",
        )?,
        command_player: PlayerId(value.command_player),
        decision_player: PlayerId(value.decision_player),
        controller: PlayerId(value.controller),
        opponent: value.opponent.map(PlayerId),
        opponents: value.opponents.into_iter().map(PlayerId).collect(),
        cards: value
            .cards
            .into_iter()
            .map(|card| {
                Ok(SemanticClashCard {
                    player: PlayerId(card.player),
                    handle: AnalysisHandle(nonzero(card.handle, "graph.pending_clash.card")?),
                    bottom: card.bottom,
                })
            })
            .collect::<Wired<_>>()?,
        controller_won: value.controller_won,
    };
    check(&result)?;
    Ok(result)
}

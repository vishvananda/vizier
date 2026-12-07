//! Turn or stack draw-replacement choice with bounded prior public answers.

use vizier_core::PlayerId;
use vizier_magic::{AnalysisHandle, SemanticDrawReplacementAnswer, SemanticPendingDrawReplacement};

use super::{WireError, WireErrorKind, Wired, nonzero, proto};

pub(super) fn encode(
    value: &SemanticPendingDrawReplacement,
) -> Wired<proto::PendingDrawReplacement> {
    if value.remaining_draws.is_some_and(|count| count <= 0) {
        return Err(WireError::new(
            WireErrorKind::OutOfRange,
            "graph.pending_draw_replacement.remaining_draws",
        ));
    }
    if value.options.is_empty()
        || value.options.len() > vizier_magic::MAX_ENUMERATED_OBJECT_CANDIDATES
    {
        return Err(WireError::new(
            WireErrorKind::OutOfRange,
            "graph.pending_draw_replacement.options",
        ));
    }
    if value.prior.len() > 64 {
        return Err(WireError::new(
            WireErrorKind::OutOfRange,
            "graph.pending_draw_replacement.prior",
        ));
    }
    Ok(proto::PendingDrawReplacement {
        remaining_draws: value.remaining_draws,
        command_player: value.command_player.0,
        decision_player: value.decision_player.0,
        draw_player: value.draw_player.0,
        options: value.options.iter().map(|source| source.0).collect(),
        // The deployed field name is `spell`; its handle also represents a
        // resolving stack ability. The field number and encoding stay stable.
        spell: value.stack_object.map(|object| object.0),
        prior: value
            .prior
            .iter()
            .map(|answer| proto::DrawReplacementAnswer {
                player: answer.player.0,
                occurrence: answer.occurrence,
                source: answer.source.map(|source| source.0),
            })
            .collect(),
        occurrence: value.occurrence,
    })
}

pub(super) fn decode(
    value: proto::PendingDrawReplacement,
) -> Wired<SemanticPendingDrawReplacement> {
    if value.remaining_draws.is_some_and(|count| count <= 0) {
        return Err(WireError::new(
            WireErrorKind::OutOfRange,
            "graph.pending_draw_replacement.remaining_draws",
        ));
    }
    if value.options.is_empty()
        || value.options.len() > vizier_magic::MAX_ENUMERATED_OBJECT_CANDIDATES
    {
        return Err(WireError::new(
            WireErrorKind::OutOfRange,
            "graph.pending_draw_replacement.options",
        ));
    }
    if value.prior.len() > 64 {
        return Err(WireError::new(
            WireErrorKind::OutOfRange,
            "graph.pending_draw_replacement.prior",
        ));
    }
    Ok(SemanticPendingDrawReplacement {
        remaining_draws: value.remaining_draws,
        stack_object: value
            .spell
            .map(|spell| nonzero(spell, "graph.pending_draw_replacement.spell").map(AnalysisHandle))
            .transpose()?,
        prior: value
            .prior
            .into_iter()
            .map(|answer| {
                Ok(SemanticDrawReplacementAnswer {
                    player: PlayerId(answer.player),
                    occurrence: answer.occurrence,
                    source: answer
                        .source
                        .map(|source| {
                            nonzero(source, "graph.pending_draw_replacement.prior.source")
                                .map(AnalysisHandle)
                        })
                        .transpose()?,
                })
            })
            .collect::<Wired<_>>()?,
        occurrence: value.occurrence,
        command_player: PlayerId(value.command_player),
        decision_player: PlayerId(value.decision_player),
        draw_player: PlayerId(value.draw_player),
        options: value
            .options
            .into_iter()
            .map(|source| {
                nonzero(source, "graph.pending_draw_replacement.options").map(AnalysisHandle)
            })
            .collect::<Wired<_>>()?,
    })
}

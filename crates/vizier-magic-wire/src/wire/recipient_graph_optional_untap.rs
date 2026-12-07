//! Recipient-bound optional untap and prior public turn replacements.

use vizier_core::PlayerId;
use vizier_magic::{AnalysisHandle, SemanticPendingOptionalUntap, SemanticPendingTurnReplacement};

use super::object_group::{decode_prior, encode_prior};
use super::{WireError, WireErrorKind, Wired, nonzero, proto};

#[path = "recipient_graph_constrained_untap.rs"]
mod constrained_untap;
pub(super) use constrained_untap::{
    encode_pending_constrained_untap, semantic_pending_constrained_untap,
};

pub(super) fn encode_pending_optional_untap(
    value: &SemanticPendingOptionalUntap,
) -> Wired<proto::PendingOptionalUntap> {
    if value.prior_cleanup.len() > 64 {
        return Err(WireError::new(
            WireErrorKind::OutOfRange,
            "graph.pending_optional_untap.prior_cleanup",
        ));
    }
    Ok(proto::PendingOptionalUntap {
        command_player: value.command_player.0,
        decision_player: value.decision_player.0,
        target: value.target.0,
        constrained_choices: value
            .constrained_choices
            .iter()
            .map(|handle| handle.0)
            .collect(),
        remaining: value.remaining.iter().map(|handle| handle.0).collect(),
        kept_tapped: value.kept_tapped.iter().map(|handle| handle.0).collect(),
        turn_replacements: encode_turn_replacements(&value.turn_replacements),
        prior_cleanup: value.prior_cleanup.iter().map(encode_prior).collect(),
        hidden_cleanup_discard_count: value.hidden_cleanup_discard_count,
    })
}

pub(super) fn semantic_pending_optional_untap(
    value: proto::PendingOptionalUntap,
) -> Wired<SemanticPendingOptionalUntap> {
    if value.prior_cleanup.len() > 64 {
        return Err(WireError::new(
            WireErrorKind::OutOfRange,
            "graph.pending_optional_untap.prior_cleanup",
        ));
    }
    let handles = |values: Vec<u64>, field| {
        values
            .into_iter()
            .map(|value| nonzero(value, field).map(AnalysisHandle))
            .collect::<Wired<Vec<_>>>()
    };
    Ok(SemanticPendingOptionalUntap {
        command_player: PlayerId(value.command_player),
        decision_player: PlayerId(value.decision_player),
        target: AnalysisHandle(nonzero(
            value.target,
            "graph.pending_optional_untap.target",
        )?),
        constrained_choices: handles(
            value.constrained_choices,
            "graph.pending_optional_untap.constrained_choices",
        )?,
        remaining: handles(value.remaining, "graph.pending_optional_untap.remaining")?,
        kept_tapped: handles(
            value.kept_tapped,
            "graph.pending_optional_untap.kept_tapped",
        )?,
        turn_replacements: semantic_turn_replacements(
            value.turn_replacements,
            "graph.pending_optional_untap.turn_replacements",
        )?,
        prior_cleanup: value
            .prior_cleanup
            .into_iter()
            .map(|prior| decode_prior(prior, "graph.pending_optional_untap.prior_cleanup"))
            .collect::<Wired<_>>()?,
        hidden_cleanup_discard_count: value.hidden_cleanup_discard_count,
    })
}

pub(super) fn encode_turn_replacements(
    values: &[Option<AnalysisHandle>],
) -> Vec<proto::PriorTurnReplacement> {
    values
        .iter()
        .map(|source| proto::PriorTurnReplacement {
            selected_source: source.map(|handle| handle.0),
        })
        .collect()
}

pub(super) fn semantic_turn_replacements(
    values: Vec<proto::PriorTurnReplacement>,
    field: &'static str,
) -> Wired<Vec<Option<AnalysisHandle>>> {
    values
        .into_iter()
        .map(|choice| {
            choice
                .selected_source
                .map(|handle| nonzero(handle, field).map(AnalysisHandle))
                .transpose()
        })
        .collect()
}

pub(super) fn encode_pending_turn_replacement(
    value: &SemanticPendingTurnReplacement,
) -> proto::PendingTurnReplacement {
    proto::PendingTurnReplacement {
        command_player: value.command_player.0,
        decision_player: value.decision_player.0,
        options: value.options.iter().map(|handle| handle.0).collect(),
        turn_replacements: encode_turn_replacements(&value.turn_replacements),
        prior_cleanup: value.prior_cleanup.iter().map(encode_prior).collect(),
        hidden_cleanup_discard_count: value.hidden_cleanup_discard_count,
    }
}

pub(super) fn semantic_pending_turn_replacement(
    value: proto::PendingTurnReplacement,
) -> Wired<SemanticPendingTurnReplacement> {
    if value.prior_cleanup.len() > 1 {
        return Err(WireError::new(
            WireErrorKind::OutOfRange,
            "graph.pending_turn_replacement.prior_cleanup",
        ));
    }
    Ok(SemanticPendingTurnReplacement {
        command_player: PlayerId(value.command_player),
        decision_player: PlayerId(value.decision_player),
        options: value
            .options
            .into_iter()
            .map(|handle| {
                nonzero(handle, "graph.pending_turn_replacement.options").map(AnalysisHandle)
            })
            .collect::<Wired<_>>()?,
        turn_replacements: semantic_turn_replacements(
            value.turn_replacements,
            "graph.pending_turn_replacement.turn_replacements",
        )?,
        prior_cleanup: value
            .prior_cleanup
            .into_iter()
            .map(|prior| decode_prior(prior, "graph.pending_turn_replacement.prior_cleanup"))
            .collect::<Wired<_>>()?,
        hidden_cleanup_discard_count: value.hidden_cleanup_discard_count,
    })
}

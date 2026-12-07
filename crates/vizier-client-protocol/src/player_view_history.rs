//! Shared containing-root checks. Primitive folds and graph-local reference
//! admission belong to the recipient worker, not this presentation decoder.
use std::collections::BTreeSet;

use prost::Message;

use crate::frame::{FrameError, FrameErrorKind};
use crate::player_view_contract::{
    MAXIMUM_PLAYER_VIEW_HISTORY_ANCHORS, MAXIMUM_PLAYER_VIEW_HISTORY_BATCHES,
    MAXIMUM_PLAYER_VIEW_HISTORY_BYTES, PLAYER_VIEW_HISTORY_CODEC_VERSION,
};
use crate::vizier::recipient::v1 as wire;

fn invalid() -> FrameError {
    FrameError::new(FrameErrorKind::InvalidShape, "player_view.history")
}

/// Check canonical history metadata against its containing root. `delivery`
/// must be the transport's actual frame sequence, when one is available.
/// This does not authenticate evidence or admit an executable graph.
/// # Errors
/// Rejects malformed, oversized, noncanonical and foreign view boundaries.
pub fn decode_player_view_history(
    view: &wire::PlayerView,
    delivery: Option<u64>,
) -> Result<Option<wire::HistoryViewDelivery>, FrameError> {
    let Some(bytes) = &view.history else {
        return Ok(None);
    };
    if bytes.len() > MAXIMUM_PLAYER_VIEW_HISTORY_BYTES {
        return Err(FrameError::new(
            FrameErrorKind::FrameTooLarge,
            "player_view.history",
        ));
    }
    let history = wire::HistoryViewDelivery::decode(&bytes[..]).map_err(FrameError::malformed)?;
    if history.schema_version != PLAYER_VIEW_HISTORY_CODEC_VERSION {
        return Err(FrameError::new(
            FrameErrorKind::UnsupportedVersion,
            "player_view.history.schema",
        ));
    }
    if history.encode_to_vec() != *bytes
        || history.committed.len() + usize::from(history.pending.is_some())
            > MAXIMUM_PLAYER_VIEW_HISTORY_BATCHES
        || history.bootstrap.as_ref().is_some_and(Vec::is_empty)
        || history.pending.as_ref().is_some_and(Vec::is_empty)
        || history.committed.iter().any(Vec::is_empty)
        || !matches!(history.summary, 1 | 2)
        || (history.summary == wire::HistoryViewSummary::Recover as i32
            && view
                .client
                .as_ref()
                .is_none_or(|client| !client.history.is_empty()))
    {
        return Err(invalid());
    }
    check_boundary(
        view,
        history.boundary.as_ref().ok_or_else(invalid)?,
        delivery,
    )?;
    let boundary = history.boundary.as_ref().ok_or_else(invalid)?;
    let rebind = history.rebind.as_ref().ok_or_else(invalid)?;
    if rebind.projection_epoch != boundary.projection_epoch
        || rebind.flow == 0
        || rebind
            .position
            .as_ref()
            .is_none_or(|cursor| cursor.scope != boundary.scope || cursor.head.is_none())
    {
        return Err(invalid());
    }
    check_mappings(&rebind.turns)?;
    check_mappings(&rebind.snapshots)?;
    Ok(Some(history))
}

fn check_boundary(
    view: &wire::PlayerView,
    boundary: &wire::HistoryViewBoundary,
    delivery: Option<u64>,
) -> Result<(), FrameError> {
    let client = view.client.as_ref().ok_or_else(invalid)?;
    let scope = view
        .recipient
        .as_ref()
        .and_then(|recipient| recipient.header.as_ref())
        .and_then(|header| header.scope.as_ref())
        .ok_or_else(invalid)?;
    if boundary.scope.as_ref() != Some(scope)
        || boundary.projection_epoch == 0
        || boundary.projection_epoch != view.projection_epoch
        || boundary.delivery == 0
        || delivery.is_some_and(|actual| actual != boundary.delivery)
        || view
            .revision
            .as_ref()
            .is_none_or(|r| r.value != boundary.revision)
        || client
            .projected_event
            .as_ref()
            .is_none_or(|e| e.value != boundary.projected_event)
        || boundary.decision_parent != view.decision_parent.as_ref().map(|id| id.value)
    {
        return Err(invalid());
    }
    match (&boundary.decision, &client.decision) {
        (None, None) => Ok(()),
        (Some(bound), Some(actual))
            if actual
                .decision
                .as_ref()
                .is_some_and(|id| id.value == bound.id)
                && actual.decision_revision == bound.revision
                && actual
                    .subject
                    .as_ref()
                    .is_some_and(|p| p.value == bound.subject)
                && actual
                    .authority
                    .as_ref()
                    .is_some_and(|p| p.value == bound.authority) =>
        {
            Ok(())
        }
        _ => Err(invalid()),
    }
}

fn check_mappings(mappings: &[wire::HistoryAnchorMapping]) -> Result<(), FrameError> {
    if mappings.len() > MAXIMUM_PLAYER_VIEW_HISTORY_ANCHORS {
        return Err(invalid());
    }
    let mut previous = 0;
    let mut streams = BTreeSet::new();
    for mapping in mappings {
        if mapping.graph <= previous || mapping.stream == 0 || !streams.insert(mapping.stream) {
            return Err(invalid());
        }
        previous = mapping.graph;
    }
    Ok(())
}

//! Presentation admission only. Recipient-worker admission owns opaque family
//! decoding, graph reconstruction and UI/graph binding against pinned content.
use prost::Message;

use crate::frame::{FrameError, FrameErrorKind};
use crate::player_view_contract::{
    MAXIMUM_PLAYER_VIEW_BYTES, MAXIMUM_PLAYER_VIEW_DECK_CARDS, MAXIMUM_PLAYER_VIEW_PARTICIPANTS,
    PRESENTED_PLAYER_VIEW_SCHEMA_VERSION,
};
use crate::public_mtg::{MTG_SCHEMA_VERSION, validate_player_view_client_state};
use crate::vizier::recipient::v1 as wire;

fn invalid(field: &'static str) -> FrameError {
    FrameError::new(FrameErrorKind::InvalidShape, field)
}

/// Decodes the public presentation and stream scope without an engine or pack.
///
/// Opaque recipient families remain untouched. This is not executable-root
/// admission: the recipient worker must validate those same bytes before use.
///
/// # Errors
/// Rejects oversized or malformed roots, unsupported presentation versions,
/// malformed public state, missing required sections and inconsistent scope.
/// History-bearing roots require `decode_player_view_client_at_delivery`.
pub fn decode_player_view_client(bytes: &[u8]) -> Result<wire::PlayerView, FrameError> {
    decode_client(bytes, None)
}

/// Decode presentation with history bound to the actual transport delivery.
/// # Errors
/// Rejects malformed roots or a history boundary from another delivery.
pub fn decode_player_view_client_at_delivery(
    bytes: &[u8],
    delivery: u64,
) -> Result<wire::PlayerView, FrameError> {
    if delivery == 0 {
        return Err(invalid("player_view.delivery"));
    }
    decode_client(bytes, Some(delivery))
}

fn decode_client(bytes: &[u8], delivery: Option<u64>) -> Result<wire::PlayerView, FrameError> {
    if bytes.len() > MAXIMUM_PLAYER_VIEW_BYTES {
        return Err(FrameError::new(
            FrameErrorKind::FrameTooLarge,
            "player_view",
        ));
    }
    let view = wire::PlayerView::decode(bytes).map_err(FrameError::malformed)?;
    if view.schema_version != PRESENTED_PLAYER_VIEW_SCHEMA_VERSION
        || view.client_schema_version != MTG_SCHEMA_VERSION
    {
        return Err(FrameError::new(
            FrameErrorKind::UnsupportedVersion,
            "player_view.schema",
        ));
    }
    let match_id = view
        .match_id
        .as_ref()
        .ok_or_else(|| invalid("player_view.match"))?;
    let viewer = view
        .viewer
        .as_ref()
        .ok_or_else(|| invalid("player_view.viewer"))?
        .value;
    let revision = view
        .revision
        .as_ref()
        .ok_or_else(|| invalid("player_view.revision"))?
        .value;
    if match_id.value.len() != 16 || viewer == 0 || view.projection_epoch == 0 {
        return Err(invalid("player_view.scope"));
    }
    let client = view
        .client
        .as_ref()
        .ok_or_else(|| invalid("player_view.client"))?;
    validate_player_view_client_state(client, revision)?;
    if !client
        .players
        .iter()
        .any(|p| p.player.as_ref().is_some_and(|p| p.value == viewer))
    {
        return Err(invalid("player_view.viewer"));
    }
    if client.decision.is_some() != view.decision_parent.is_some()
        || view.decision_parent.as_ref().is_some_and(|p| p.value == 0)
        || client
            .decision
            .as_ref()
            .is_some_and(|d| d.authority.as_ref().is_none_or(|p| p.value != viewer))
    {
        return Err(invalid("player_view.decision_parent"));
    }
    let recipient = view
        .recipient
        .as_ref()
        .ok_or_else(|| invalid("player_view.recipient"))?;
    let header = recipient
        .header
        .as_ref()
        .ok_or_else(|| invalid("player_view.header"))?;
    let scope = header
        .scope
        .as_ref()
        .ok_or_else(|| invalid("player_view.stream_scope"))?;
    if header.envelope_version != 1
        || scope.session != match_id.value
        || scope.recipient != viewer
        || scope.rules.len() != 32
        || scope.content.len() != 32
        || scope.schema == 0
        || recipient.families.len() != 3
        || header.capabilities.len() != 3
        || header
            .capabilities
            .iter()
            .enumerate()
            .any(|(i, c)| c.family != [1, 2, 3][i] || c.version == 0)
        || recipient.families.iter().any(Vec::is_empty)
    {
        return Err(invalid("player_view.recipient_scope"));
    }
    validate_presentation(&view)?;
    if delivery.is_none() && view.history.is_some() {
        return Err(invalid("player_view.transport_delivery"));
    }
    crate::decode_player_view_history(&view, delivery)?;
    Ok(view)
}

fn validate_presentation(view: &wire::PlayerView) -> Result<(), FrameError> {
    let presentation = view
        .presentation
        .as_ref()
        .ok_or_else(|| invalid("player_view.presentation"))?;
    let decks = view
        .deck_context
        .as_ref()
        .ok_or_else(|| invalid("player_view.deck_context"))?;
    let evaluation = view
        .evaluation
        .as_ref()
        .ok_or_else(|| invalid("player_view.evaluation"))?;
    let client = view.client.as_ref().expect("validated client");
    let mut players = client
        .players
        .iter()
        .map(|p| p.player.as_ref().expect("validated player").value)
        .collect::<Vec<_>>();
    players.sort_unstable();
    let participants = presentation
        .participants
        .iter()
        .map(|p| p.player.as_ref().map(|p| p.value))
        .collect::<Vec<_>>();
    let disclosed = decks
        .decks
        .iter()
        .map(|p| p.player.as_ref().map(|p| p.value))
        .collect::<Vec<_>>();
    let expected = players.into_iter().map(Some).collect::<Vec<_>>();
    if participants != expected
        || disclosed != expected
        || expected.len() > MAXIMUM_PLAYER_VIEW_PARTICIPANTS
        || !matches!(presentation.art_publication_hash.len(), 0 | 32)
        || decks.format_policy_hash.len() != 32
        || presentation
            .participants
            .iter()
            .any(|p| p.display_name.len() > 512 || p.deck_back_id.len() > 256)
        || view.text_recipes.len() > 4096
        || view.trigger_text_recipes.len() > 4096
        || evaluation.permanents.len() != client.battlefield.len()
    {
        return Err(invalid("player_view.presentation"));
    }
    for deck in &decks.decks {
        if deck
            .cards
            .checked_add(deck.sideboard_cards)
            .is_none_or(|n| n > MAXIMUM_PLAYER_VIEW_DECK_CARDS)
            || (deck.exact && deck.definitions.len() != deck.cards as usize)
            || (!deck.exact && !deck.definitions.is_empty())
            || (deck.sideboard_exact
                && deck.sideboard_definitions.len() != deck.sideboard_cards as usize)
            || (!deck.sideboard_exact && !deck.sideboard_definitions.is_empty())
        {
            return Err(invalid("player_view.deck_disclosure"));
        }
    }
    Ok(())
}

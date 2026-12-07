//! One match-player export, assembled from one projection and checked as one
//! recipient-scoped boundary when imported.
use std::collections::{BTreeMap, BTreeSet};

use prost::Message;
use vizier_core::{ClientCommandId, MatchId, PlayerId};
use vizier_magic::{CardPack, PlayerView, PlayerViewError, VisiblePermanentDefinition};
use vizier_protocol::vizier::{core::v1 as core, mtg::v2 as mtg, recipient::v1 as wire};

use super::recipient_checkpoint::{
    decode_recipient_checkpoint_message, encode_recipient_checkpoint_message,
};
use super::{
    RecipientCapabilities, RecipientCheckpointCodecError, WireError, decode_view, encode_view,
};

#[path = "player_view_decks.rs"]
mod decks;
#[path = "player_view_evaluation.rs"]
mod evaluation;
#[path = "player_view_history.rs"]
mod history;
pub use history::DecodedPlayerViewHistory;
#[path = "player_view_text.rs"]
mod text;
use text::{decode_recipe_body, encode_recipe, encode_recipe_body};

pub use vizier_protocol::{
    MAXIMUM_PLAYER_VIEW_BYTES, PLAYER_VIEW_SCHEMA_VERSION, PRESENTED_PLAYER_VIEW_SCHEMA_VERSION,
};

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ViewParticipantPresentation {
    pub display_name: String,
    pub deck_back_id: String,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ViewCardPrinting {
    pub printing_id: String,
    pub finish_id: String,
}

/// Cosmetic facts under the same scope and handles as one recipient view.
/// The card map contains only currently face-visible cards with assignments.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PlayerViewPresentation {
    pub participants: BTreeMap<PlayerId, ViewParticipantPresentation>,
    pub art_publication_hash: Option<[u8; 32]>,
    pub cards: BTreeMap<u64, ViewCardPrinting>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum PlayerViewCodecError {
    TooLarge,
    Malformed,
    UnsupportedVersion,
    MissingField(&'static str),
    InvalidField(&'static str),
    Content,
    Client(WireError),
    Recipient(RecipientCheckpointCodecError),
    View(PlayerViewError),
    History(vizier_magic::PlayerViewHistoryError),
    HistoryCodec(super::RecipientHistoryCodecError),
}

pub(super) type CodecResult<T> = Result<T, PlayerViewCodecError>;

/// Encodes the validated in-memory boundary, not independently projected
/// UI and recipient payloads.
///
/// # Errors
/// Rejects an unencodable recipient graph, invalid text substitution, or
/// a message beyond the view byte limit.
pub fn encode_player_view(value: &PlayerView) -> CodecResult<Vec<u8>> {
    let message = encode_player_view_message(value)?;
    encode_message(&message)
}

fn encode_player_view_message(value: &PlayerView) -> CodecResult<wire::PlayerView> {
    use PlayerViewCodecError as Error;
    let history = history::encode(value)?;
    let recipient = history::recipient_for_encoding(value)?;
    let mut client = encode_view(value.view(), value.projection_epoch());
    if value
        .history_admission()
        .is_some_and(|history| history.summary() == vizier_magic::PlayerViewHistorySummary::Recover)
        && let Some(client) = &mut client.client
    {
        client.history.clear();
    }
    let text_recipes = value
        .text_recipes()
        .iter()
        .map(|(handle, recipe)| encode_recipe(*handle, recipe))
        .collect::<CodecResult<Vec<_>>>()?;
    let trigger_text_recipes = value
        .trigger_text_recipes()
        .iter()
        .map(|(candidate_id, recipe)| {
            Ok(wire::TriggerTextRecipe {
                candidate_id: *candidate_id,
                text: Some(encode_recipe_body(recipe)?),
            })
        })
        .collect::<CodecResult<Vec<_>>>()?;
    let message = wire::PlayerView {
        schema_version: PLAYER_VIEW_SCHEMA_VERSION,
        match_id: Some(core::MatchId {
            value: value.match_id().0.to_vec(),
        }),
        client_schema_version: client.schema_version,
        viewer: client.viewer,
        revision: client.revision,
        projection_epoch: client.projection_epoch,
        client: client.client,
        recipient: Some(encode_recipient_checkpoint_message(&recipient).map_err(Error::Client)?),
        text_recipes,
        decision_parent: value
            .decision_parent()
            .map(|id| core::ClientCommandId { value: id.0 }),
        presentation: None,
        deck_context: value.deck_context().map(decks::encode).transpose()?,
        evaluation: value.evaluation_permanents().map(evaluation::encode),
        trigger_text_recipes,
        history,
    };
    Ok(message)
}

fn encode_message(message: &wire::PlayerView) -> CodecResult<Vec<u8>> {
    if message.encoded_len() > MAXIMUM_PLAYER_VIEW_BYTES {
        return Err(PlayerViewCodecError::TooLarge);
    }
    Ok(message.encode_to_vec())
}

/// Decodes one recipient view against its pinned content and verifies scope,
/// handle bindings, canonical recipe order and catalog references.
///
/// # Errors
/// Rejects an unsupported or malformed message, another match/recipient or
/// content scope, and recipes not bound to visible objects in this view.
pub fn decode_player_view(bytes: &[u8], pack: &CardPack) -> CodecResult<PlayerView> {
    use PlayerViewCodecError as Error;
    if bytes.len() > MAXIMUM_PLAYER_VIEW_BYTES {
        return Err(Error::TooLarge);
    }
    let message = wire::PlayerView::decode(bytes).map_err(|_| Error::Malformed)?;
    decode_player_view_message(message, pack)
}

/// Decode and admit history with its containing root and actual issued delivery.
/// A failure revokes current admission without changing committed history.
/// # Errors
/// Rejects missing history, stale/foreign delivery, invalid evidence or bindings,
/// summary disagreement and incomplete recovery.
pub fn decode_player_view_with_history(
    bytes: &[u8],
    pack: &CardPack,
    delivery: u64,
    session: &mut vizier_magic::PlayerViewHistorySession,
) -> CodecResult<PlayerView> {
    session.revoke();
    let mut message = decode_root_message(bytes)?;
    let metadata = history::decode_metadata(&message, delivery)?;
    message.history = None;
    let view = decode_player_view_message(message, pack)?;
    history::decode_input(view, pack, delivery, metadata)?
        .prepare(session)
        .map(vizier_magic::PreparedPlayerViewHistory::commit)
}

fn decode_root_message(bytes: &[u8]) -> CodecResult<wire::PlayerView> {
    if bytes.len() > MAXIMUM_PLAYER_VIEW_BYTES {
        return Err(PlayerViewCodecError::TooLarge);
    }
    wire::PlayerView::decode(bytes).map_err(|_| PlayerViewCodecError::Malformed)
}

fn decode_player_view_message(
    message: wire::PlayerView,
    pack: &CardPack,
) -> CodecResult<PlayerView> {
    use PlayerViewCodecError as Error;
    if message.history.is_some() {
        return Err(Error::MissingField("transport_delivery"));
    }
    if message.schema_version != PLAYER_VIEW_SCHEMA_VERSION || message.presentation.is_some() {
        return Err(Error::UnsupportedVersion);
    }
    let match_id = message.match_id.ok_or(Error::MissingField("match_id"))?;
    let match_id = MatchId(
        match_id
            .value
            .try_into()
            .map_err(|_| Error::InvalidField("match_id"))?,
    );
    let view = decode_view(mtg::MagicViewSnapshot {
        schema_version: message.client_schema_version,
        viewer: message.viewer,
        revision: message.revision,
        projection_epoch: message.projection_epoch,
        client: message.client,
    })
    .map_err(Error::Client)?;
    let recipient = decode_recipient_checkpoint_message(
        message.recipient.ok_or(Error::MissingField("recipient"))?,
        pack,
        &RecipientCapabilities::current(),
    )
    .map_err(Error::Recipient)?;
    let mut text_recipes = BTreeMap::new();
    for item in message.text_recipes {
        let handle = item
            .object
            .ok_or(Error::MissingField("text_recipes.object"))?
            .value;
        if handle == 0
            || text_recipes
                .last_key_value()
                .is_some_and(|(last, _)| *last >= handle)
        {
            return Err(Error::InvalidField("text_recipes.object"));
        }
        text_recipes.insert(
            handle,
            decode_recipe_body(
                item.text.ok_or(Error::MissingField("text_recipes.text"))?,
                pack,
            )?,
        );
    }
    let mut trigger_text_recipes = BTreeMap::new();
    for item in message.trigger_text_recipes {
        if item.candidate_id == 0
            || trigger_text_recipes
                .last_key_value()
                .is_some_and(|(last, _)| *last >= item.candidate_id)
        {
            return Err(Error::InvalidField("trigger_text_recipes.candidate_id"));
        }
        trigger_text_recipes.insert(
            item.candidate_id,
            decode_recipe_body(
                item.text
                    .ok_or(Error::MissingField("trigger_text_recipes.text"))?,
                pack,
            )?,
        );
    }
    let decision_parent = message.decision_parent.map(|id| ClientCommandId(id.value));
    let deck_context = message
        .deck_context
        .map(|context| decks::decode(context, pack))
        .transpose()?;
    let evaluation = message.evaluation.map(evaluation::decode).transpose()?;
    let value = PlayerView::from_parts(
        pack,
        match_id,
        message.projection_epoch,
        view,
        recipient,
        (text_recipes, trigger_text_recipes),
        decision_parent,
    )
    .map_err(Error::View)?;
    let value = match deck_context {
        Some(context) => value
            .with_deck_context(pack, context)
            .map_err(Error::View)?,
        None => value,
    };
    match evaluation {
        Some(facts) => value.with_evaluation_permanents(facts).map_err(Error::View),
        None => Ok(value),
    }
}

/// Encodes one complete recipient view with match-pinned public metadata and
/// printing choices only on currently face-visible card handles.
///
/// # Errors
/// Rejects a missing participant, invalid cosmetic identifier, a hidden-card
/// printing, or an oversized view.
pub fn encode_presented_player_view(
    value: &PlayerView,
    presentation: &PlayerViewPresentation,
) -> CodecResult<Vec<u8>> {
    if value.deck_context().is_none() {
        return Err(PlayerViewCodecError::MissingField("deck_context"));
    }
    if value.evaluation_permanents().is_none() {
        return Err(PlayerViewCodecError::MissingField("evaluation"));
    }
    validate_presentation(value, presentation)?;
    let mut message = encode_player_view_message(value)?;
    message.schema_version = PRESENTED_PLAYER_VIEW_SCHEMA_VERSION;
    message.presentation = Some(wire::MatchPresentation {
        participants: presentation
            .participants
            .iter()
            .map(|(player, item)| wire::ParticipantPresentation {
                player: Some(core::PlayerId { value: player.0 }),
                display_name: item.display_name.clone(),
                deck_back_id: item.deck_back_id.clone(),
            })
            .collect(),
        art_publication_hash: presentation
            .art_publication_hash
            .map_or_else(Vec::new, |hash| hash.to_vec()),
    });
    let client = message
        .client
        .as_mut()
        .ok_or(PlayerViewCodecError::MissingField("client"))?;
    decorate_client(client, &presentation.cards)?;
    encode_message(&message)
}

/// Decodes the complete single-export view, rejecting cosmetic facts that
/// could expose a hidden card or disagree with the recipient's visible IDs.
///
/// # Errors
/// Rejects malformed scope, participant, art, printing, or game facts.
pub fn decode_presented_player_view(
    bytes: &[u8],
    pack: &CardPack,
) -> CodecResult<(PlayerView, PlayerViewPresentation)> {
    use PlayerViewCodecError as Error;
    if bytes.len() > MAXIMUM_PLAYER_VIEW_BYTES {
        return Err(Error::TooLarge);
    }
    let message = wire::PlayerView::decode(bytes).map_err(|_| Error::Malformed)?;
    decode_presented_player_view_message(message, pack)
}

fn decode_presented_player_view_message(
    mut message: wire::PlayerView,
    pack: &CardPack,
) -> CodecResult<(PlayerView, PlayerViewPresentation)> {
    use PlayerViewCodecError as Error;
    if message.schema_version != PRESENTED_PLAYER_VIEW_SCHEMA_VERSION {
        return Err(Error::UnsupportedVersion);
    }
    if message.deck_context.is_none() {
        return Err(Error::MissingField("deck_context"));
    }
    if message.evaluation.is_none() {
        return Err(Error::MissingField("evaluation"));
    }
    let public = message
        .presentation
        .take()
        .ok_or(Error::MissingField("presentation"))?;
    let cards = extract_printings(
        message
            .client
            .as_ref()
            .ok_or(Error::MissingField("client"))?,
    )?;
    let mut participants = BTreeMap::new();
    let mut last_player = 0;
    for item in public.participants {
        let player = item
            .player
            .ok_or(Error::MissingField("presentation.player"))?
            .value;
        if player == 0 || player <= last_player {
            return Err(Error::InvalidField("presentation.participants"));
        }
        last_player = player;
        participants.insert(
            PlayerId(player),
            ViewParticipantPresentation {
                display_name: item.display_name,
                deck_back_id: item.deck_back_id,
            },
        );
    }
    let art_publication_hash = match public.art_publication_hash.as_slice() {
        [] => None,
        bytes => Some(
            bytes
                .try_into()
                .map_err(|_| Error::InvalidField("presentation.art_publication_hash"))?,
        ),
    };
    message.schema_version = PLAYER_VIEW_SCHEMA_VERSION;
    let view = decode_player_view_message(message, pack)?;
    let presentation = PlayerViewPresentation {
        participants,
        art_publication_hash,
        cards,
    };
    validate_presentation(&view, &presentation)?;
    Ok((view, presentation))
}

/// Admit the history only after validating the same root's cosmetic metadata.
/// # Errors
/// Rejects invalid presentation, evidence, graph bindings or transport scope.
pub fn decode_presented_player_view_with_history(
    bytes: &[u8],
    pack: &CardPack,
    delivery: u64,
    session: &mut vizier_magic::PlayerViewHistorySession,
) -> CodecResult<(PlayerView, PlayerViewPresentation)> {
    session.revoke();
    let (input, presentation) = decode_presented_player_view_history_input(bytes, pack, delivery)?;
    let view = input.prepare(session)?.commit();
    Ok((view, presentation))
}

/// Decode the complete presented root before choosing or borrowing its owner.
/// Consumer validation must succeed before committing the prepared candidate.
/// # Errors
/// Rejects invalid presentation, history encoding or actual transport delivery.
pub fn decode_presented_player_view_history_input(
    bytes: &[u8],
    pack: &CardPack,
    delivery: u64,
) -> CodecResult<(DecodedPlayerViewHistory, PlayerViewPresentation)> {
    let mut message = decode_root_message(bytes)?;
    let metadata = history::decode_metadata(&message, delivery)?;
    message.history = None;
    let (view, presentation) = decode_presented_player_view_message(message, pack)?;
    let input = history::decode_input(view, pack, delivery, metadata)?;
    Ok((input, presentation))
}

fn validate_presentation(
    value: &PlayerView,
    presentation: &PlayerViewPresentation,
) -> CodecResult<()> {
    use PlayerViewCodecError as Error;
    let view = value.view();
    let players = view
        .players
        .iter()
        .map(|player| player.id)
        .collect::<BTreeSet<_>>();
    if presentation
        .participants
        .keys()
        .copied()
        .collect::<BTreeSet<_>>()
        != players
    {
        return Err(Error::InvalidField("presentation.participants"));
    }
    for item in presentation.participants.values() {
        if item.display_name.is_empty()
            || item.display_name.len() > 80
            || item.display_name.trim() != item.display_name
            || item.display_name.chars().any(char::is_control)
            || !bounded_identifier(&item.deck_back_id, 128)
        {
            return Err(Error::InvalidField("presentation.participants"));
        }
    }
    let mut visible_cards = BTreeSet::new();
    for player in &view.players {
        visible_cards.extend(player.hand.iter().map(|card| card.handle));
    }
    for zone in &view.zones {
        visible_cards.extend(zone.cards.iter().map(|card| card.handle));
    }
    visible_cards.extend(view.battlefield.iter().filter_map(|permanent| {
        (!permanent.face_down
            && matches!(permanent.definition, VisiblePermanentDefinition::Card(_)))
        .then_some(permanent.handle)
    }));
    visible_cards.extend(view.stack.iter().filter_map(|object| {
        (!object.face_down && object.definition.is_some()).then_some(object.handle)
    }));
    for (handle, card) in &presentation.cards {
        if *handle == 0
            || !visible_cards.contains(handle)
            || !bounded_identifier(&card.printing_id, 180)
            || !bounded_identifier(&card.finish_id, 64)
        {
            return Err(Error::InvalidField("presentation.cards"));
        }
    }
    Ok(())
}

fn bounded_identifier(value: &str, maximum: usize) -> bool {
    !value.is_empty()
        && value.len() <= maximum
        && value
            .bytes()
            .all(|byte| byte.is_ascii_alphanumeric() || b"_.:-".contains(&byte))
}

fn decorate_client(
    client: &mut mtg::MagicClientState,
    cards: &BTreeMap<u64, ViewCardPrinting>,
) -> CodecResult<()> {
    let mut applied = BTreeSet::new();
    for player in &mut client.players {
        for card in &mut player.hand {
            apply_printing(
                card.handle.as_ref(),
                &mut card.printing_id,
                &mut card.finish_id,
                cards,
                &mut applied,
            );
        }
    }
    for zone in &mut client.zones {
        for card in &mut zone.cards {
            apply_printing(
                card.handle.as_ref(),
                &mut card.printing_id,
                &mut card.finish_id,
                cards,
                &mut applied,
            );
        }
    }
    for permanent in &mut client.battlefield {
        if !permanent.face_down && permanent.definition.is_some() {
            apply_printing(
                permanent.handle.as_ref(),
                &mut permanent.printing_id,
                &mut permanent.finish_id,
                cards,
                &mut applied,
            );
        }
    }
    for object in &mut client.stack {
        if !object.face_down && object.definition.is_some() {
            apply_printing(
                object.handle.as_ref(),
                &mut object.printing_id,
                &mut object.finish_id,
                cards,
                &mut applied,
            );
        }
    }
    if applied.len() != cards.len() {
        return Err(PlayerViewCodecError::InvalidField("presentation.cards"));
    }
    Ok(())
}

fn apply_printing(
    handle: Option<&core::ViewHandle>,
    printing_id: &mut Option<String>,
    finish_id: &mut Option<String>,
    cards: &BTreeMap<u64, ViewCardPrinting>,
    applied: &mut BTreeSet<u64>,
) {
    if let Some((handle, card)) = handle
        .map(|item| item.value)
        .and_then(|handle| cards.get(&handle).map(|card| (handle, card)))
    {
        *printing_id = Some(card.printing_id.clone());
        *finish_id = Some(card.finish_id.clone());
        applied.insert(handle);
    }
}

fn extract_printings(
    client: &mtg::MagicClientState,
) -> CodecResult<BTreeMap<u64, ViewCardPrinting>> {
    let mut seen = BTreeMap::new();
    for player in &client.players {
        for card in &player.hand {
            read_printing(
                card.handle.as_ref(),
                card.printing_id.as_deref(),
                card.finish_id.as_deref(),
                true,
                &mut seen,
            )?;
        }
    }
    for zone in &client.zones {
        for card in &zone.cards {
            read_printing(
                card.handle.as_ref(),
                card.printing_id.as_deref(),
                card.finish_id.as_deref(),
                true,
                &mut seen,
            )?;
        }
    }
    for permanent in &client.battlefield {
        read_printing(
            permanent.handle.as_ref(),
            permanent.printing_id.as_deref(),
            permanent.finish_id.as_deref(),
            !permanent.face_down && permanent.definition.is_some(),
            &mut seen,
        )?;
    }
    for object in &client.stack {
        read_printing(
            object.handle.as_ref(),
            object.printing_id.as_deref(),
            object.finish_id.as_deref(),
            !object.face_down && object.definition.is_some(),
            &mut seen,
        )?;
    }
    Ok(seen
        .into_iter()
        .filter_map(|(handle, printing)| printing.map(|printing| (handle, printing)))
        .collect())
}

fn read_printing(
    handle: Option<&core::ViewHandle>,
    printing_id: Option<&str>,
    finish_id: Option<&str>,
    visible_card: bool,
    seen: &mut BTreeMap<u64, Option<ViewCardPrinting>>,
) -> CodecResult<()> {
    use PlayerViewCodecError as Error;
    let printing = match (printing_id, finish_id) {
        (None, None) => None,
        (Some(printing_id), Some(finish_id)) if visible_card => Some(ViewCardPrinting {
            printing_id: printing_id.to_owned(),
            finish_id: finish_id.to_owned(),
        }),
        _ => return Err(Error::InvalidField("presentation.cards")),
    };
    let Some(handle) = handle else {
        return if printing.is_none() {
            Ok(())
        } else {
            Err(Error::MissingField("presentation.cards.handle"))
        };
    };
    if handle.value == 0
        || seen
            .get(&handle.value)
            .is_some_and(|existing| existing != &printing)
    {
        return Err(Error::InvalidField("presentation.cards"));
    }
    seen.insert(handle.value, printing);
    Ok(())
}

#[cfg(test)]
#[path = "player_view_tests.rs"]
mod tests;

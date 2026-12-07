//! A search request over a loaded recipient checkpoint. Decklists, prefix
//! actions and limits reuse the V8 messages, and results travel as a V8
//! search response. Resource ceilings belong to the kernel that runs it.
use std::collections::BTreeMap;

use prost::Message;
use vizier_content_magic::CardDefId;
use vizier_core::PlayerId;
use vizier_magic::bot_search::{SearchLimits, TurnObjective};
use vizier_magic::{CardPack, SimulationAction};
use vizier_protocol::vizier::analysis::v8 as analysis;
use vizier_protocol::vizier::recipient::v1 as wire;

use super::analysis_search::{decode_limits, encode_limits};
use super::{WireError, WireErrorKind, analysis_action};

/// Version of the search request's fields and meanings.
pub const RECIPIENT_SEARCH_REQUEST_VERSION: u32 = 2;
/// An encoded request above this size rejects before decoding.
pub const MAXIMUM_RECIPIENT_SEARCH_REQUEST_BYTES: usize = 1024 * 1024;
/// Public actions one request may replay after its checkpoint.
pub const MAXIMUM_RECIPIENT_SEARCH_PREFIX: usize = 256;
/// Declared cards across all decklists, as for V8.
const MAXIMUM_DECLARED_CARDS: usize = vizier_magic::MAX_COMBAT_ANALYSIS_CARDS;

#[derive(Debug, Clone)]
pub struct RecipientSearchRequest {
    /// The epoch of the checkpoint this search expects.
    pub root_epoch: u64,
    pub decklists: BTreeMap<PlayerId, Vec<CardDefId>>,
    /// Public actions since the checkpoint, replayed in every world.
    pub prefix: Vec<SimulationAction>,
    pub seed: [u8; 32],
    pub worlds: u32,
    pub limits: SearchLimits,
    /// A player who must win by the end of a turn, as a puzzle requires.
    pub objective: Option<TurnObjective>,
}

#[must_use]
pub fn encode_recipient_search_request(value: &RecipientSearchRequest) -> Vec<u8> {
    wire::SearchRequest {
        schema_version: RECIPIENT_SEARCH_REQUEST_VERSION,
        root_epoch: value.root_epoch,
        decklists: value
            .decklists
            .iter()
            .map(|(player, cards)| analysis::Decklist {
                player: player.0,
                definitions: cards.iter().map(|card| card.index()).collect(),
            })
            .collect(),
        prefix: value.prefix.iter().map(analysis_action::encode).collect(),
        seed: value.seed.to_vec(),
        worlds: value.worlds,
        limits: Some(encode_limits(value.limits)),
        objective: value.objective.map(|objective| wire::Objective {
            player: objective.player.0,
            last_turn: objective.last_turn,
        }),
    }
    .encode_to_vec()
}

/// Decodes a request for a kernel pinned to `pack`.
/// # Errors
/// Rejects oversized or malformed bytes, another version, epoch zero,
/// decklists out of order or naming definitions outside the pack, too many
/// declared cards or prefix actions, a seed of the wrong size, missing
/// limits and an objective for player or turn zero.
pub fn decode_recipient_search_request(
    bytes: &[u8],
    pack: &CardPack,
) -> Result<RecipientSearchRequest, WireError> {
    if bytes.len() > MAXIMUM_RECIPIENT_SEARCH_REQUEST_BYTES {
        return Err(error(WireErrorKind::MessageTooLarge));
    }
    let value =
        wire::SearchRequest::decode(bytes).map_err(|_| error(WireErrorKind::MalformedProtobuf))?;
    if value.schema_version != RECIPIENT_SEARCH_REQUEST_VERSION {
        return Err(error(WireErrorKind::UnsupportedVersion));
    }
    if value.root_epoch == 0 {
        return Err(error(WireErrorKind::InvalidId));
    }
    if value
        .decklists
        .iter()
        .map(|deck| deck.definitions.len())
        .sum::<usize>()
        > MAXIMUM_DECLARED_CARDS
        || value.prefix.len() > MAXIMUM_RECIPIENT_SEARCH_PREFIX
    {
        return Err(error(WireErrorKind::CollectionTooLarge));
    }
    let mut decklists = BTreeMap::new();
    for deck in value.decklists {
        if deck.player == 0
            || decklists
                .last_key_value()
                .is_some_and(|(last, _): (&PlayerId, _)| last.0 >= deck.player)
        {
            return Err(error(WireErrorKind::InvalidId));
        }
        let cards = deck
            .definitions
            .into_iter()
            .map(|index| {
                let card = CardDefId::from_index(index);
                pack.catalog()
                    .card(card)
                    .map(|_| card)
                    .ok_or(error(WireErrorKind::InvalidContentReference))
            })
            .collect::<Result<Vec<_>, _>>()?;
        decklists.insert(PlayerId(deck.player), cards);
    }
    Ok(RecipientSearchRequest {
        root_epoch: value.root_epoch,
        decklists,
        prefix: value
            .prefix
            .into_iter()
            .map(analysis_action::decode)
            .collect::<Result<_, _>>()?,
        seed: value
            .seed
            .try_into()
            .map_err(|_| error(WireErrorKind::InvalidHash))?,
        worlds: value.worlds,
        limits: decode_limits(value.limits.ok_or(error(WireErrorKind::MissingField))?)?,
        objective: value
            .objective
            .map(|objective| {
                if objective.player == 0 || objective.last_turn == 0 {
                    return Err(error(WireErrorKind::InvalidId));
                }
                Ok(TurnObjective {
                    player: PlayerId(objective.player),
                    last_turn: objective.last_turn,
                })
            })
            .transpose()?,
    })
}

fn error(kind: WireErrorKind) -> WireError {
    WireError::new(kind, "recipient.search")
}

#[cfg(test)]
#[path = "recipient_search_tests.rs"]
mod tests;

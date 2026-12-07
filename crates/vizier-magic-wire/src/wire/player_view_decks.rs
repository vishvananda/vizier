//! The deck-disclosure component of one player view. It has no private-list
//! fallback: a size-only seat contains no definition identities on the wire.

use vizier_content_magic::CardDefId;
use vizier_core::{Hash256, PlayerId};
use vizier_magic::CardPack;
use vizier_magic::bot_search::{BotMatchContext, DeckDisclosure};
use vizier_protocol::vizier::{core::v1 as core, recipient::v1 as wire};

use super::{CodecResult, PlayerViewCodecError};

use vizier_protocol::{
    MAXIMUM_PLAYER_VIEW_DECK_CARDS as MAXIMUM_DECK_CARDS,
    MAXIMUM_PLAYER_VIEW_PARTICIPANTS as MAXIMUM_PLAYERS,
};

pub(super) fn encode(context: &BotMatchContext) -> CodecResult<wire::MatchDeckContext> {
    let format = context
        .format_policy_hash()
        .ok_or(PlayerViewCodecError::InvalidField(
            "deck_context.format_policy_hash",
        ))?;
    let decks = context
        .seats()
        .map(|(player, disclosure)| {
            let cards = disclosure.size();
            let sideboard = context
                .sideboard_disclosure(player)
                .ok_or(PlayerViewCodecError::InvalidField("deck_context.sideboard"))?;
            let sideboard_cards = sideboard.size();
            if cards
                .checked_add(sideboard_cards)
                .is_none_or(|total| total > MAXIMUM_DECK_CARDS)
            {
                return Err(PlayerViewCodecError::InvalidField("deck_context.cards"));
            }
            let (exact, definitions) = match disclosure {
                DeckDisclosure::Exact(definitions) => {
                    (true, definitions.iter().map(|card| card.index()).collect())
                }
                DeckDisclosure::Undisclosed { .. } => (false, Vec::new()),
            };
            let (sideboard_exact, sideboard_definitions) = match sideboard {
                DeckDisclosure::Exact(definitions) => {
                    (true, definitions.iter().map(|card| card.index()).collect())
                }
                DeckDisclosure::Undisclosed { .. } => (false, Vec::new()),
            };
            Ok(wire::StartingDeckDisclosure {
                player: Some(core::PlayerId { value: player.0 }),
                exact,
                cards,
                definitions,
                sideboard_exact,
                sideboard_cards,
                sideboard_definitions,
            })
        })
        .collect::<CodecResult<Vec<_>>>()?;
    if decks.is_empty() || decks.len() > MAXIMUM_PLAYERS {
        return Err(PlayerViewCodecError::InvalidField("deck_context.decks"));
    }
    Ok(wire::MatchDeckContext {
        format_policy_hash: format.0.to_vec(),
        decks,
    })
}

pub(super) fn decode(
    value: wire::MatchDeckContext,
    pack: &CardPack,
) -> CodecResult<BotMatchContext> {
    let format = Hash256(
        value
            .format_policy_hash
            .try_into()
            .map_err(|_| PlayerViewCodecError::InvalidField("deck_context.format_policy_hash"))?,
    );
    if value.decks.is_empty() || value.decks.len() > MAXIMUM_PLAYERS {
        return Err(PlayerViewCodecError::InvalidField("deck_context.decks"));
    }
    let mut last_player = 0;
    let mut decks = std::collections::BTreeMap::new();
    let mut sideboards = std::collections::BTreeMap::new();
    for item in value.decks {
        let player = item
            .player
            .ok_or(PlayerViewCodecError::MissingField("deck_context.player"))?
            .value;
        if player == 0
            || player <= last_player
            || item
                .cards
                .checked_add(item.sideboard_cards)
                .is_none_or(|total| total > MAXIMUM_DECK_CARDS)
        {
            return Err(PlayerViewCodecError::InvalidField("deck_context.decks"));
        }
        last_player = player;
        let disclosure = if item.exact {
            if u32::try_from(item.definitions.len()) != Ok(item.cards) {
                return Err(PlayerViewCodecError::InvalidField(
                    "deck_context.definitions",
                ));
            }
            DeckDisclosure::Exact(
                item.definitions
                    .into_iter()
                    .map(CardDefId::from_index)
                    .collect(),
            )
        } else {
            if !item.definitions.is_empty() {
                return Err(PlayerViewCodecError::InvalidField(
                    "deck_context.definitions",
                ));
            }
            DeckDisclosure::Undisclosed { cards: item.cards }
        };
        let sideboard = if item.sideboard_exact {
            if u32::try_from(item.sideboard_definitions.len()) != Ok(item.sideboard_cards) {
                return Err(PlayerViewCodecError::InvalidField(
                    "deck_context.sideboard_definitions",
                ));
            }
            DeckDisclosure::Exact(
                item.sideboard_definitions
                    .into_iter()
                    .map(CardDefId::from_index)
                    .collect(),
            )
        } else {
            if !item.sideboard_definitions.is_empty() {
                return Err(PlayerViewCodecError::InvalidField(
                    "deck_context.sideboard_definitions",
                ));
            }
            DeckDisclosure::Undisclosed {
                cards: item.sideboard_cards,
            }
        };
        decks.insert(PlayerId(player), disclosure);
        sideboards.insert(PlayerId(player), sideboard);
    }
    BotMatchContext::new_with_sideboards(pack, decks, sideboards)
        .map(|context| context.with_format_policy_hash(format))
        .map_err(|_| PlayerViewCodecError::InvalidField("deck_context.definitions"))
}

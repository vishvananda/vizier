//! What a bot is permitted to know about the decks in a match.
//!
//! Search now accepts a root-hypothesis source, but the live recipient kernel
//! still supplies the exact-list source and refuses a seat without a disclosed
//! list. That is true of the Adventure roster, where a monster's list is
//! authored, and it is not true of a match against a deck a player built. The
//! [learned search plan](../../../../design/bot-learned-search.md) names the
//! consequence as the one failure self-play cannot fix at any corpus size:
//! against a deck the bot was not told about there is nothing to sample.
//!
//! This is the type that says so. Each seat's starting main deck and sideboard
//! are disclosed separately, exactly or by size, and a caller that wants an
//! exact map must handle the seat that cannot supply one. Nothing here samples,
//! weights or guesses a composition; the
//! [composition plan](../../../../design/bot-composition-learning.md) owns the
//! prior and the posterior, and this is the contract they will be handed.
//!
//! The context holds only what a recipient is permitted to know. The trusted
//! match engine may derive it from immutable starting cards, but an
//! undisclosed seat contributes only its main and sideboard sizes. Two matches whose permitted
//! disclosure agrees have the same [`BotMatchContext::digest`] however their
//! concealed cards actually fall.

use std::collections::BTreeMap;

use vizier_content_magic::CardDefId;
use vizier_core::{CanonicalHasher, Hash256, PlayerId};

use crate::state::{ComponentOrigin, ComponentOwner};
use crate::{CardPack, MagicEngine};

/// What a seat's starting main deck or sideboard is permitted to say.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum DeckDisclosure {
    /// The exact starting list. A registered list, an authored monster recipe
    /// or the bot's own deck.
    Exact(Vec<CardDefId>),
    /// Only the size. There is no list to draw a world from, so a consumer
    /// either refuses or consults a prior over compositions; no prior is
    /// built, and inventing one here would be the guess this type exists to
    /// prevent.
    Undisclosed { cards: u32 },
}

impl DeckDisclosure {
    /// How many cards the deck started with, which is public either way.
    #[must_use]
    pub fn size(&self) -> u32 {
        match self {
            Self::Exact(cards) => u32::try_from(cards.len()).unwrap_or(u32::MAX),
            Self::Undisclosed { cards } => *cards,
        }
    }

    #[must_use]
    pub const fn is_exact(&self) -> bool {
        matches!(self, Self::Exact(_))
    }
}

/// What can be wrong with a match context.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ContextError {
    /// The context was bound to other content than the pack in hand.
    Content { expected: Hash256, found: Hash256 },
    /// The context was bound to another ruleset.
    Rules { expected: Hash256, found: Hash256 },
    /// A card the pack does not define.
    UnknownCard { player: PlayerId, card: CardDefId },
    /// A consumer that needs every list exactly met a seat without one.
    Undisclosed { player: PlayerId },
    /// Starting physical cards do not form one contiguous deck per seat.
    DeckOrigin,
}

impl std::fmt::Display for ContextError {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Content { .. } => formatter.write_str("context is bound to other content"),
            Self::Rules { .. } => formatter.write_str("context is bound to another ruleset"),
            Self::UnknownCard { player, card } => {
                write!(
                    formatter,
                    "{player:?} declared a card the pack has no {card:?}"
                )
            }
            Self::Undisclosed { player } => {
                write!(formatter, "{player:?} has no disclosed decklist")
            }
            Self::DeckOrigin => formatter.write_str("invalid starting deck origins"),
        }
    }
}

impl std::error::Error for ContextError {}

/// The decks a bot may reason about, bound to the content they are lists of.
///
/// Pinning the content and the ruleset is not ceremony. A dense `CardDefId` is
/// an index into one pack, so the same list read against another pack is a
/// different deck, and a context that outlives its pack would be read as decks
/// nobody registered.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct BotMatchContext {
    content: Hash256,
    rules: Hash256,
    format_policy: Option<Hash256>,
    decks: BTreeMap<PlayerId, DeckDisclosure>,
    sideboards: BTreeMap<PlayerId, DeckDisclosure>,
}

impl BotMatchContext {
    /// Derives only the disclosure a recipient may see from immutable
    /// pre-shuffle physical cards. The caller supplies the match-pinned policy;
    /// an ordinary private match reveals the recipient's own list and only
    /// each other seat's size.
    ///
    /// # Errors
    /// Rejects a missing recipient or malformed starting deck slots.
    pub fn for_recipient(
        engine: &MagicEngine,
        recipient: PlayerId,
        public_decklists: bool,
    ) -> Result<Self, ContextError> {
        let players = engine.players();
        if !players.contains(&recipient) {
            return Err(ContextError::DeckOrigin);
        }
        let mut slots = players
            .iter()
            .map(|player| (*player, BTreeMap::new()))
            .collect::<BTreeMap<PlayerId, BTreeMap<u32, CardDefId>>>();
        let mut outside = players
            .iter()
            .map(|player| (*player, Vec::new()))
            .collect::<BTreeMap<PlayerId, Vec<CardDefId>>>();
        let initial = engine.initial_state();
        let seat_players = initial
            .participants
            .seats
            .iter()
            .map(|seat| (seat.seat, seat.player))
            .collect::<BTreeMap<_, _>>();
        for (_, component) in initial.components.iter() {
            match component.origin {
                ComponentOrigin::Deck { seat, slot } => {
                    let player = *seat_players.get(&seat).ok_or(ContextError::DeckOrigin)?;
                    if slots
                        .get_mut(&player)
                        .ok_or(ContextError::DeckOrigin)?
                        .insert(slot, component.definition)
                        .is_some()
                    {
                        return Err(ContextError::DeckOrigin);
                    }
                }
                ComponentOrigin::OutsideGame => {
                    let ComponentOwner::Player(player) = component.owner else {
                        return Err(ContextError::DeckOrigin);
                    };
                    outside
                        .get_mut(&player)
                        .ok_or(ContextError::DeckOrigin)?
                        .push(component.definition);
                }
                ComponentOrigin::CreatedByRule { .. }
                | ComponentOrigin::CarriedIntoRestart { .. }
                | ComponentOrigin::Scenario { .. } => {}
            }
        }
        let decks = slots
            .into_iter()
            .map(|(player, slots)| {
                if slots
                    .keys()
                    .copied()
                    .enumerate()
                    .any(|(index, slot)| u32::try_from(index) != Ok(slot))
                {
                    return Err(ContextError::DeckOrigin);
                }
                let disclosure = if player == recipient || public_decklists {
                    let mut cards = slots.into_values().collect::<Vec<_>>();
                    cards.sort_unstable();
                    DeckDisclosure::Exact(cards)
                } else {
                    DeckDisclosure::Undisclosed {
                        cards: u32::try_from(slots.len()).map_err(|_| ContextError::DeckOrigin)?,
                    }
                };
                Ok((player, disclosure))
            })
            .collect::<Result<_, _>>()?;
        let sideboards = outside
            .into_iter()
            .map(|(player, mut cards)| {
                let disclosure = if player == recipient || public_decklists {
                    cards.sort_unstable();
                    DeckDisclosure::Exact(cards)
                } else {
                    DeckDisclosure::Undisclosed {
                        cards: u32::try_from(cards.len()).map_err(|_| ContextError::DeckOrigin)?,
                    }
                };
                Ok((player, disclosure))
            })
            .collect::<Result<_, ContextError>>()?;
        Ok(
            Self::new_with_sideboards(engine.card_pack(), decks, sideboards)?
                .with_format_policy_hash(engine.state().header().format_hash),
        )
    }

    /// Binds a disclosure to the pack its identities index.
    ///
    /// # Errors
    /// Reports a declared card the pack does not define.
    pub fn new(
        pack: &CardPack,
        decks: BTreeMap<PlayerId, DeckDisclosure>,
    ) -> Result<Self, ContextError> {
        let sideboards = decks
            .keys()
            .map(|player| (*player, DeckDisclosure::Exact(Vec::new())))
            .collect();
        Self::new_with_sideboards(pack, decks, sideboards)
    }

    /// Bind main and starting sideboard disclosure to the same participants.
    ///
    /// # Errors
    /// Rejects different seat sets or a definition absent from the pack.
    pub fn new_with_sideboards(
        pack: &CardPack,
        decks: BTreeMap<PlayerId, DeckDisclosure>,
        sideboards: BTreeMap<PlayerId, DeckDisclosure>,
    ) -> Result<Self, ContextError> {
        if !decks.keys().eq(sideboards.keys()) {
            return Err(ContextError::DeckOrigin);
        }
        for (player, disclosure) in decks.iter().chain(&sideboards) {
            if let DeckDisclosure::Exact(cards) = disclosure {
                for card in cards {
                    if pack.get(*card).is_none() {
                        return Err(ContextError::UnknownCard {
                            player: *player,
                            card: *card,
                        });
                    }
                }
            }
        }
        Ok(Self {
            content: pack.canonical_hash(),
            rules: pack.ruleset().hash(),
            format_policy: None,
            decks,
            sideboards,
        })
    }

    /// Pins the format policy that constrains an undisclosed composition.
    #[must_use]
    pub fn with_format_policy_hash(mut self, hash: Hash256) -> Self {
        self.format_policy = Some(hash);
        self
    }

    #[must_use]
    pub const fn format_policy_hash(&self) -> Option<Hash256> {
        self.format_policy
    }

    /// Every seat this context speaks for.
    pub fn seats(&self) -> impl Iterator<Item = (PlayerId, &DeckDisclosure)> {
        self.decks
            .iter()
            .map(|(player, disclosure)| (*player, disclosure))
    }

    #[must_use]
    pub fn disclosure(&self, player: PlayerId) -> Option<&DeckDisclosure> {
        self.decks.get(&player)
    }

    /// Starting outside-game inventory, not the current remaining count.
    #[must_use]
    pub fn sideboard_disclosure(&self, player: PlayerId) -> Option<&DeckDisclosure> {
        self.sideboards.get(&player)
    }

    /// Whether every seat is disclosed exactly, which is the only case the
    /// search supports today.
    #[must_use]
    pub fn fully_disclosed(&self) -> bool {
        self.decks.values().all(DeckDisclosure::is_exact)
            && self.sideboards.values().all(DeckDisclosure::is_exact)
    }

    /// Checks the context against the pack a caller is about to search with.
    ///
    /// # Errors
    /// Reports content or ruleset the context was not bound to.
    pub fn bound_to(&self, pack: &CardPack) -> Result<(), ContextError> {
        let content = pack.canonical_hash();
        if content != self.content {
            return Err(ContextError::Content {
                expected: self.content,
                found: content,
            });
        }
        let rules = pack.ruleset().hash();
        if rules != self.rules {
            return Err(ContextError::Rules {
                expected: self.rules,
                found: rules,
            });
        }
        Ok(())
    }

    /// The exact lists, in the shape the search takes today.
    ///
    /// # Errors
    /// Names the first seat with no disclosed list rather than inventing one.
    pub fn declared(&self) -> Result<BTreeMap<PlayerId, Vec<CardDefId>>, ContextError> {
        self.decks
            .iter()
            .map(|(player, disclosure)| match disclosure {
                DeckDisclosure::Exact(cards) => Ok((*player, cards.clone())),
                DeckDisclosure::Undisclosed { .. } => {
                    Err(ContextError::Undisclosed { player: *player })
                }
            })
            .collect()
    }

    /// Starting sideboards where permitted. Current outside-game inventory
    /// may be smaller after a card is brought into the game.
    ///
    /// # Errors
    /// Names the first undisclosed sideboard.
    pub fn declared_sideboards(&self) -> Result<BTreeMap<PlayerId, Vec<CardDefId>>, ContextError> {
        self.sideboards
            .iter()
            .map(|(player, disclosure)| match disclosure {
                DeckDisclosure::Exact(cards) => Ok((*player, cards.clone())),
                DeckDisclosure::Undisclosed { .. } => {
                    Err(ContextError::Undisclosed { player: *player })
                }
            })
            .collect()
    }

    /// An identity of everything the context permits, and of nothing else.
    ///
    /// Main deck and sideboard are separate multisets. An undisclosed seat
    /// contributes only their sizes, so concealed identities cannot affect
    /// the digest.
    #[must_use]
    pub fn digest(&self) -> Hash256 {
        let mut hash = CanonicalHasher::new(b"vizier-bot-match-context-v3");
        hash.hash(self.content);
        hash.hash(self.rules);
        match self.format_policy {
            Some(format) => {
                hash.tag(1);
                hash.hash(format);
            }
            None => hash.tag(0),
        }
        hash.u64(self.decks.len() as u64);
        for (player, disclosure) in &self.decks {
            hash.u32(player.0);
            hash_disclosure(&mut hash, disclosure);
            hash_disclosure(&mut hash, &self.sideboards[player]);
        }
        hash.finish()
    }
}

fn hash_disclosure(hash: &mut CanonicalHasher, disclosure: &DeckDisclosure) {
    match disclosure {
        DeckDisclosure::Exact(cards) => {
            let mut sorted: Vec<u32> = cards.iter().map(|card| card.index()).collect();
            sorted.sort_unstable();
            hash.tag(1);
            hash.u64(sorted.len() as u64);
            for card in sorted {
                hash.u32(card);
            }
        }
        DeckDisclosure::Undisclosed { cards } => {
            hash.tag(0);
            hash.u32(*cards);
        }
    }
}

#[cfg(test)]
#[path = "context_tests.rs"]
mod context_tests;

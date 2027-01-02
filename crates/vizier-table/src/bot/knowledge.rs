//! What a seat knows from its messages: where its event stream stands, which
//! cards it saw go to a hand, and the decks it was told.

use std::collections::BTreeMap;

use magic_table_proto::{
    CardRef, DeckSpec, DisclosedDeck, PlayerView, RedactedEvent, SeatId, SeatObservation,
    StreamCursor, ZoneKind, compute_cursor_digest,
};

use super::BotError;
use crate::handles::{GENESIS_CURSOR_DIGEST, splitmix64};

#[derive(Clone, Debug, Default)]
pub(super) struct Knowledge {
    cursor: Option<StreamCursor>,
    /// Cards that an opponent is known to hold.
    hands: BTreeMap<SeatId, Vec<CardRef>>,
    decks: BTreeMap<SeatId, DeckSpec>,
}

/// What a delivery means for the seat's event stream.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Delivery {
    /// The events follow the ones before.
    InOrder,
    /// Events are missing and the delivery has no observation to go on from.
    Gap,
}

impl Knowledge {
    pub(super) fn for_game(
        own: Option<(SeatId, &DeckSpec)>,
        others: &BTreeMap<SeatId, DisclosedDeck>,
    ) -> Self {
        let disclosed = others.iter().filter_map(|(&seat, deck)| match deck {
            DisclosedDeck::Exact { deck } => Some((seat, deck.clone())),
            DisclosedDeck::CountsOnly { .. } => None,
        });
        Self {
            decks: own
                .map(|(seat, deck)| (seat, deck.clone()))
                .into_iter()
                .chain(disclosed)
                .collect(),
            ..Self::default()
        }
    }

    pub(super) const fn cursor(&self) -> Option<&StreamCursor> {
        self.cursor.as_ref()
    }

    /// Takes a delivery in. A seat that has no stream yet, or has missed
    /// events, goes on from an observation and forgets the hands it knew.
    pub(super) fn receive(
        &mut self,
        cursor: &StreamCursor,
        events: &[RedactedEvent],
        observation: Option<&SeatObservation>,
    ) -> Result<Delivery, BotError> {
        let (seq, digest) = self
            .cursor
            .as_ref()
            .map_or((0, GENESIS_CURSOR_DIGEST), |last| {
                (last.seq, last.digest.as_str())
            });
        if cursor.prev_seq != seq {
            if observation.is_none() {
                return Ok(Delivery::Gap);
            }
            self.hands.clear();
            self.cursor = Some(cursor.clone());
            return Ok(Delivery::InOrder);
        }
        if cursor.seq != seq + events.len() as u64 {
            return Err(BotError::BrokenStream { seq: cursor.seq });
        }
        // A repeated delivery has no events and keeps the digest. Only the
        // first one chains an empty list.
        let repeated = events.is_empty() && cursor.digest == digest;
        if !repeated {
            let chained = compute_cursor_digest(digest, cursor.viewer, cursor.seq, events)
                .map_err(|_| BotError::BrokenStream { seq: cursor.seq })?;
            if chained != cursor.digest {
                return Err(BotError::BrokenStream { seq: cursor.seq });
            }
        }
        for event in events {
            self.note(event);
        }
        self.cursor = Some(cursor.clone());
        Ok(Delivery::InOrder)
    }

    fn note(&mut self, event: &RedactedEvent) {
        let RedactedEvent::ZoneMove {
            owner,
            from,
            to,
            card,
            ..
        } = event
        else {
            return;
        };
        let hand = self.hands.entry(*owner).or_default();
        if from.zone == ZoneKind::Hand {
            match card {
                Some(card) => {
                    if let Some(at) = hand.iter().position(|known| known == card) {
                        hand.remove(at);
                    }
                }
                // Any of the known cards may be the one that left.
                None => hand.clear(),
            }
        }
        if to.zone == ZoneKind::Hand {
            hand.extend(card.clone());
        }
    }

    /// Cards for the hidden zones of `player`: the known hand first, then a
    /// seeded draw from what is left of the deck. It is shorter than `count`
    /// when the deck is not known.
    pub(super) fn sample_hidden(
        &self,
        player: &PlayerView,
        observation: &SeatObservation,
        seed: u64,
        count: usize,
    ) -> Vec<CardRef> {
        let mut out = Vec::new();
        if player.hand.is_none() {
            let tracked = self.hands.get(&player.seat).map_or(&[][..], Vec::as_slice);
            let known = if player.known_hand_cards.is_empty() {
                tracked
            } else {
                &player.known_hand_cards
            };
            out.extend(known.iter().take(player.hand_count as usize).cloned());
        }
        let mut pool = self.remaining_deck(player, observation, &out);
        let mut random = splitmix64(seed ^ u64::from(player.seat.0));
        for last in (1..pool.len()).rev() {
            random = splitmix64(random);
            let other = usize::try_from(random % (last as u64 + 1)).unwrap_or(0);
            pool.swap(last, other);
        }
        out.extend(pool.into_iter().cloned());
        out.truncate(count);
        out
    }

    /// The deck without the cards that the observation shows or `known` names.
    fn remaining_deck(
        &self,
        player: &PlayerView,
        observation: &SeatObservation,
        known: &[CardRef],
    ) -> Vec<&CardRef> {
        let Some(deck) = self.decks.get(&player.seat) else {
            return Vec::new();
        };
        let seat = player.seat;
        let mut seen: BTreeMap<&str, u32> = BTreeMap::new();
        let boards = observation.players.iter().flat_map(|player| {
            let permanents = player
                .battlefield
                .iter()
                .filter(move |permanent| permanent.owner == seat && !permanent.is_token)
                .filter_map(|permanent| permanent.card.as_ref());
            let cards = player
                .hand
                .iter()
                .flatten()
                .chain(&player.graveyard)
                .chain(&player.exile)
                .chain(&player.command)
                .filter(move |card| card.owner == seat)
                .filter_map(|card| card.card.as_ref());
            permanents.chain(cards)
        });
        for card in boards.chain(known) {
            *seen.entry(&card.full_name).or_default() += 1;
        }
        let mut pool = Vec::new();
        for entry in &deck.main {
            let gone = seen.entry(&entry.card.full_name).or_default();
            let used = (*gone).min(entry.count);
            *gone -= used;
            pool.extend((used..entry.count).map(|_| &entry.card));
        }
        pool
    }

    /// Every card of the decks that the seat was told.
    pub(super) fn deck_cards(&self) -> impl Iterator<Item = &CardRef> {
        self.decks
            .values()
            .flat_map(|deck| &deck.main)
            .map(|entry| &entry.card)
    }
}

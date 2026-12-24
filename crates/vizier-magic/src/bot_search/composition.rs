//! What is known about a deck's shape, and how firmly.
//!
//! The [strategy](../../../../design/bot-composition-embeddings.md) sets one
//! hard constraint, and it is why this is a bucket rather than a vector: **a
//! deck summary is the same for every candidate at a decision**, so added to
//! a leaf value it moves every sibling equally and reorders nothing. Three
//! fits have paid for that, most plainly the residual whose entire held-out
//! gain was recognising which deck it faced and which played 0.403. So a
//! summary is never a token on its own; it is something other families cross
//! with.
//!
//! The second thing it has to get right is that **an unknown deck is never
//! unknown**. Two facts see to that, and an earlier version of this type
//! threw both away by folding every undisclosed opponent into one bucket:
//!
//! 1. **Legality bounds it.** A deck is drawn from the legal pool, which is
//!    the pinned pack, and that is a far smaller thing than "any cards".
//!    With nothing else to go on, the pool's own shape is the prior, and it
//!    is a real prior rather than a refusal to have one.
//! 2. **Every card seen sharpens it.** A permanent on the battlefield, a
//!    card in the graveyard, a spell on the stack — each one is a card of
//!    that deck, revealed. By the middle of a game a good deal of a
//!    sixty-card list has shown itself, and a summary that still says
//!    "undisclosed" is discarding what the game has already told it.
//!
//! So a summary carries two things: a **shape**, and how much **evidence**
//! the shape rests on. Nine shapes and four evidence levels. The model is
//! told how far to trust the shape rather than being handed a shape and left
//! to guess, which is the "posterior-weighted embedding plus uncertainty and
//! pool context" the [composition plan](../../../../design/bot-composition-learning.md)
//! asks for, at the coarsest resolution that can carry it.
//!
//! No card identity goes in. Identity is what every fit reaches for and what
//! has hurt each of them; a shape is what transfers to a list the corpus has
//! never seen.

use vizier_content_magic::CardDefId;

use crate::CardPack;

/// How many shapes a deck can take: creature share in thirds against average
/// cost in thirds.
const SHAPES: u32 = 9;

/// How firmly a shape is held.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum Evidence {
    /// Nothing of this deck has been seen. The shape is the legal pool's,
    /// which is what legality alone implies.
    Pool,
    /// A few of its cards have been seen: enough to move the shape, not
    /// enough to trust it.
    Few,
    /// Enough of its cards have been seen that the shape is mostly the
    /// deck's own.
    Many,
    /// The list was disclosed. The shape is exact.
    Disclosed,
}

impl Evidence {
    const COUNT: u32 = 4;

    /// Cards seen, read as how far the shape can be trusted. A sixty-card
    /// deck shows its character well before it shows all of itself.
    const fn of_count(seen: usize) -> Self {
        match seen {
            0 => Self::Pool,
            1..=7 => Self::Few,
            _ => Self::Many,
        }
    }

    const fn index(self) -> u32 {
        match self {
            Self::Pool => 0,
            Self::Few => 1,
            Self::Many => 2,
            Self::Disclosed => 3,
        }
    }
}

/// How many buckets a summary can take.
pub const COMPOSITION_BUCKETS: u32 = SHAPES * Evidence::COUNT;

/// A deck's shape, coarsely, and how firmly it is held.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct CompositionSummary {
    shape: u32,
    evidence: Evidence,
}

impl Default for CompositionSummary {
    fn default() -> Self {
        Self::blind()
    }
}

impl CompositionSummary {
    /// The prior of a caller that has not supplied the pool: the first
    /// shape, held with no evidence. A poorer prior than the pool's own and
    /// never a wrong one, since the evidence level says how little it rests
    /// on.
    #[must_use]
    pub const fn blind() -> Self {
        Self {
            shape: 0,
            evidence: Evidence::Pool,
        }
    }

    /// The bucket a cross uses.
    #[must_use]
    pub const fn bucket(self) -> u32 {
        self.shape * Evidence::COUNT + self.evidence.index()
    }

    #[must_use]
    pub const fn evidence(self) -> Evidence {
        self.evidence
    }

    /// What legality alone implies: the shape of the pool every deck is
    /// drawn from.
    ///
    /// This is the prior a search starts an undisclosed match with, and it
    /// is a poor description of any one deck and a much better one than
    /// nothing. A deck is not a uniform sample of its pool, which is what
    /// the evidence level is for: the model learns how little to lean on a
    /// shape held only this firmly.
    #[must_use]
    pub fn of_pool(pack: &CardPack) -> Self {
        // A match pack holds the declared cards of the players. They are not
        // the pool that legality gives, and some of them are not public.
        if pack.match_content().is_some() {
            return Self::blind();
        }
        Self::of_definition_pool(pack, pack.catalog().cards.iter().map(|card| card.id))
    }

    /// Coarse shape of a pinned, match-admitted card domain. The caller owns
    /// legality and scenario filtering; this does not estimate deck weights.
    #[must_use]
    pub fn of_definition_pool(pack: &CardPack, cards: impl IntoIterator<Item = CardDefId>) -> Self {
        let mut counts = ShapeCounts::default();
        for card in cards {
            counts.add(pack, card);
        }
        Self {
            shape: counts.shape().unwrap_or(0),
            evidence: Evidence::Pool,
        }
    }

    /// A disclosed list, read exactly.
    #[must_use]
    pub fn of_deck(pack: &CardPack, cards: &[CardDefId]) -> Self {
        shape_of(pack, cards).map_or_else(
            || Self::of_pool(pack),
            |shape| Self {
                shape,
                evidence: Evidence::Disclosed,
            },
        )
    }

    /// An undisclosed deck, read from the cards of it that have been seen.
    ///
    /// `prior` is what to fall back on when nothing has been seen yet, which
    /// should be [`Self::of_pool`]: legality is knowledge and the opening
    /// position should carry it rather than a shrug.
    #[must_use]
    pub fn of_counts(counts: &ShapeCounts, prior: Self) -> Self {
        let evidence = Evidence::of_count(counts.cards());
        if evidence == Evidence::Pool {
            return prior;
        }
        counts
            .shape()
            .map_or(prior, |shape| Self { shape, evidence })
    }

    /// As [`Self::of_counts`], from a slice.
    #[must_use]
    pub fn of_seen(pack: &CardPack, seen: &[CardDefId], prior: Self) -> Self {
        let mut counts = ShapeCounts::default();
        for card in seen {
            counts.add(pack, *card);
        }
        Self::of_counts(&counts, prior)
    }
}

/// Cards counted toward a shape, one at a time.
///
/// An accumulator rather than a slice, because the encoder reads the cards
/// an opponent has shown at every leaf and must not allocate to do it.
#[derive(Debug, Clone, Copy, Default)]
pub struct ShapeCounts {
    creatures: u32,
    spells: u32,
    cost: i64,
    cards: usize,
}

impl ShapeCounts {
    /// Counts one card. Lands say nothing about a deck's character and are
    /// skipped, but they still count as a card seen.
    pub fn add(&mut self, pack: &CardPack, card: CardDefId) {
        self.cards += 1;
        if pack.is_land(card) {
            return;
        }
        self.spells += 1;
        self.cost += pack.definition_mana_value(card).unwrap_or(0);
        if pack.is_creature(card) {
            self.creatures += 1;
        }
    }

    /// How many cards were counted, land or not.
    #[must_use]
    pub const fn cards(&self) -> usize {
        self.cards
    }

    /// Creature share in thirds against average cost in thirds. `None` when
    /// nothing but land was counted.
    #[must_use]
    pub fn shape(&self) -> Option<u32> {
        if self.spells == 0 {
            return None;
        }
        let share = (self.creatures * 3 / self.spells).min(2);
        let curve = match self.cost / i64::from(self.spells) {
            ..=2 => 0,
            3..=4 => 1,
            _ => 2,
        };
        Some(share * 3 + curve)
    }
}

fn shape_of(pack: &CardPack, cards: &[CardDefId]) -> Option<u32> {
    let mut counts = ShapeCounts::default();
    for card in cards {
        counts.add(pack, *card);
    }
    counts.shape()
}

#[cfg(test)]
#[path = "composition_tests.rs"]
mod composition_tests;

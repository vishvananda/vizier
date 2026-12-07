//! The token schema, reconstructed so the tools can read a weight back as
//! the fact it prices.
//!
//! A weight file is a flat table of slots. The key space is enumerated from
//! the schema rather than stored, which keeps the file small and a
//! description never stale. Enumerating more than a family can produce would
//! claim slots belonging to other families, so the bounds come from
//! [`Family::part_bounds`] and nowhere else.

use std::collections::BTreeMap;

use vizier_magic::CardPack;
use vizier_magic::bot_search::LinearModel;
use vizier_magic::bot_search::features::{Family, TOKEN_SLOTS, TokenKey, describe};

/// No family reaches this slot.
const NONE: u8 = u8::MAX;

/// The families keyed on a named card. They are the ones that cannot
/// generalize across decks: a model has no weight for a card outside its
/// corpus, and a weight for one it saw five times is memory rather than
/// value. The plan asks for them to be priced as a correction and for a
/// control that drops all four at once.
pub const IDENTITY: [Family; 4] = [
    Family::HandCard,
    Family::Permanent,
    Family::Graveyard,
    Family::Stack,
];

/// Which facts reach which slots.
pub struct Schema {
    keys: BTreeMap<u32, TokenKey>,
    families: Vec<u8>,
}

impl Schema {
    /// Reconstructs the schema for a pack of `definitions` cards.
    #[must_use]
    pub fn new(definitions: u32) -> Self {
        let mut keys: BTreeMap<u32, TokenKey> = BTreeMap::new();
        let mut families = vec![NONE; TOKEN_SLOTS];
        for family in Family::ALL {
            let index = u8::try_from(family.index()).unwrap_or(NONE);
            for key in family.keys(definitions) {
                let slot = key.slot();
                keys.entry(slot).or_insert(key);
                let cell = &mut families[slot as usize];
                if *cell == NONE {
                    *cell = index;
                }
            }
        }
        Self { keys, families }
    }

    /// A fact that reaches this slot, when one does. Distinct keys may
    /// collide; the first in family order is the one reported.
    #[must_use]
    pub fn key(&self, slot: u32) -> Option<TokenKey> {
        self.keys.get(&slot).copied()
    }

    #[must_use]
    pub fn family(&self, slot: u32) -> Option<Family> {
        let index = self.families[slot as usize];
        Family::ALL
            .into_iter()
            .find(|family| u8::try_from(family.index()).unwrap_or(NONE) == index)
    }

    /// Whether a slot belongs to a family keyed on a named card.
    #[must_use]
    pub fn is_identity(&self, slot: u32) -> bool {
        self.family(slot)
            .is_some_and(|family| IDENTITY.contains(&family))
    }

    /// Every slot one family occupies.
    #[must_use]
    pub fn family_slots(&self, family: Family) -> std::collections::BTreeSet<u32> {
        self.keys
            .iter()
            .filter(|(_, key)| key.family == family)
            .map(|(slot, _)| *slot)
            .collect()
    }

    /// Every slot any of `families` occupies, which is how the control drops
    /// four families at once.
    #[must_use]
    pub fn slots_of(&self, families: &[Family]) -> std::collections::BTreeSet<u32> {
        self.keys
            .iter()
            .filter(|(_, key)| families.contains(&key.family))
            .map(|(slot, _)| *slot)
            .collect()
    }

    /// The model's nonzero weights that the schema can reach, largest
    /// magnitude first.
    #[must_use]
    pub fn ranked(&self, model: &LinearModel) -> Vec<(i32, u32)> {
        let mut ranked: Vec<(i32, u32)> = self
            .keys
            .keys()
            .map(|slot| (model.weight(*slot), *slot))
            .filter(|(weight, _)| *weight != 0)
            .collect();
        ranked.sort_unstable_by_key(|(weight, slot)| (-i64::from(weight.abs()), *slot));
        ranked
    }

    /// Reads one slot back as the fact it prices.
    #[must_use]
    pub fn describe(&self, slot: u32, pack: &CardPack) -> String {
        self.key(slot)
            .map_or_else(|| format!("slot {slot}"), |key| describe(key, pack))
    }

    /// How many of the `top` largest weights price a named card. This is
    /// stage A's gate read directly: the first run's largest terms were
    /// `graveyard theirs Lord of Atlantis` and its mirror, which is a model
    /// recognizing the deck rather than valuing the position.
    #[must_use]
    pub fn identity_share(&self, model: &LinearModel, top: usize) -> (usize, usize) {
        let ranked = self.ranked(model);
        let head = &ranked[..top.min(ranked.len())];
        let identity = head
            .iter()
            .filter(|(_, slot)| self.is_identity(*slot))
            .count();
        (identity, head.len())
    }
}

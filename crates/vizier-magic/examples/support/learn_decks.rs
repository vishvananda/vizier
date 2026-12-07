//! Decks the learning experiment plays, named by card so the lists read as
//! the sources they came from. The monster recipes are the Revised opponents
//! authored in the Adventure repository (`src/content/revised-opponents.ts`);
//! only those whose every card is in the pinned Unlimited playtest pack are
//! listed here. The two vanilla decks are the ones the hosted browser duel
//! harness uses, so a result here is comparable with the recorded duel
//! batches.

use vizier_content_magic::CardDefId;
use vizier_magic::CardPack;

/// One deck: a display name and its cards with quantities.
pub struct Deck {
    pub name: &'static str,
    pub cards: &'static [(&'static str, u32)],
}

impl Deck {
    /// Resolves the deck against a pack, repeating each card by its count.
    ///
    /// # Errors
    /// Names one card the pack does not define.
    pub(crate) fn resolve(&self, pack: &CardPack) -> Result<Vec<CardDefId>, String> {
        let mut cards = Vec::new();
        for (name, count) in self.cards {
            let id = pack
                .id_for_name(name)
                .ok_or_else(|| format!("{}: unknown card {name}", self.name))?;
            cards.extend(std::iter::repeat_n(id, *count as usize));
        }
        Ok(cards)
    }

    #[must_use]
    pub fn size(&self) -> u32 {
        self.cards.iter().map(|(_, count)| count).sum()
    }
}

/// The white vanilla duel deck the browser harness plays.
pub const VANILLA_WHITE: Deck = Deck {
    name: "vanilla-white",
    cards: &[
        ("Plains", 18),
        ("Savannah Lions", 10),
        ("Pearled Unicorn", 12),
    ],
};

/// The green vanilla duel deck the browser harness plays.
pub const VANILLA_GREEN: Deck = Deck {
    name: "vanilla-green",
    cards: &[
        ("Forest", 18),
        ("Grizzly Bears", 10),
        ("Ironroot Treefolk", 6),
        ("Craw Wurm", 6),
    ],
};

/// Revised opponent `woodland-scout`.
pub const WOODLAND_SCOUT: Deck = Deck {
    name: "woodland-scout",
    cards: &[
        ("Forest", 26),
        ("Ley Druid", 3),
        ("Llanowar Elves", 3),
        ("Wooden Sphere", 3),
        ("Giant Growth", 4),
        ("Wanderlust", 3),
        ("Wall of Wood", 2),
        ("Shanodin Dryads", 2),
        ("Giant Spider", 2),
        ("Craw Wurm", 4),
        ("Ironroot Treefolk", 2),
        ("Instill Energy", 3),
        ("Cockatrice", 1),
        ("Fungusaur", 1),
        ("Grizzly Bears", 3),
    ],
};

/// Revised opponent `ford-sentinel`.
pub const FORD_SENTINEL: Deck = Deck {
    name: "ford-sentinel",
    cards: &[
        ("Plains", 21),
        ("Swords to Plowshares", 4),
        ("Disenchant", 3),
        ("Holy Strength", 4),
        ("Holy Armor", 3),
        ("Meekstone", 3),
        ("Benalish Hero", 4),
        ("Mesa Pegasus", 4),
        ("Samite Healer", 4),
        ("Savannah Lions", 2),
        ("White Knight", 4),
        ("Blessing", 4),
    ],
};

/// Revised opponent `moss-wolf`.
pub const MOSS_WOLF: Deck = Deck {
    name: "moss-wolf",
    cards: &[
        ("Swamp", 23),
        ("Throne of Bone", 3),
        ("Nevinyrral's Disk", 4),
        ("Wall of Bone", 2),
        ("Drudge Skeletons", 4),
        ("Will-o'-the-Wisp", 4),
        ("Jayemdae Tome", 2),
        ("Frozen Shade", 3),
        ("Sengir Vampire", 3),
        ("Unholy Strength", 4),
        ("Dark Ritual", 2),
        ("Scavenging Ghoul", 3),
        ("Drain Life", 2),
        ("Weakness", 3),
    ],
};

/// Revised opponent `goblin-raider`.
pub const GOBLIN_RAIDER: Deck = Deck {
    name: "goblin-raider",
    cards: &[
        ("Mountain", 24),
        ("Mons's Goblin Raiders", 4),
        ("Goblin King", 4),
        ("Goblin Balloon Brigade", 4),
        ("Gray Ogre", 4),
        ("Hurloon Minotaur", 4),
        ("Lightning Bolt", 4),
        ("Fireball", 4),
        ("Shatter", 4),
        ("Firebreathing", 4),
    ],
};

/// Revised opponent `elementalist`.
pub const ELEMENTALIST: Deck = Deck {
    name: "elementalist",
    cards: &[
        ("Island", 12),
        ("Mountain", 12),
        ("Water Elemental", 4),
        ("Fire Elemental", 4),
        ("Earth Elemental", 4),
        ("Air Elemental", 4),
        ("Prodigal Sorcerer", 4),
        ("Lightning Bolt", 4),
        ("Counterspell", 4),
        ("Unsummon", 4),
        ("Fireball", 4),
    ],
};

/// Revised opponent `river-scout`. Its Arabian Nights and Antiquities cards
/// are outside the Unlimited pack and inside the combined supported one.
pub const RIVER_SCOUT: Deck = Deck {
    name: "river-scout",
    cards: &[
        ("Island", 22),
        ("Drain Power", 3),
        ("Crystal Rod", 4),
        ("Counterspell", 2),
        ("Unsummon", 4),
        ("Phantasmal Forces", 4),
        ("Phantom Monster", 4),
        ("Unstable Mutation", 4),
        ("Prodigal Sorcerer", 2),
        ("Dancing Scimitar", 3),
        ("Dragon Engine", 3),
        ("Hurkyl's Recall", 2),
        ("Ornithopter", 3),
    ],
};

/// Revised opponent `keep-wolf`.
pub const KEEP_WOLF: Deck = Deck {
    name: "keep-wolf",
    cards: &[
        ("Mountain", 23),
        ("Iron Star", 3),
        ("Firebreathing", 4),
        ("Goblin Balloon Brigade", 4),
        ("Uthden Troll", 4),
        ("Dwarven Warriors", 4),
        ("Hurloon Minotaur", 2),
        ("Dragon Whelp", 2),
        ("Lightning Bolt", 4),
        ("Dragon Engine", 3),
        ("Meekstone", 2),
        ("Burrowing", 3),
        ("Shatter", 2),
    ],
};

/// Revised opponent `merfolk-shaman`.
pub const MERFOLK_SHAMAN: Deck = Deck {
    name: "merfolk-shaman",
    cards: &[
        ("Island", 24),
        ("Merfolk of the Pearl Trident", 4),
        ("Lord of Atlantis", 4),
        ("Prodigal Sorcerer", 4),
        ("Water Elemental", 4),
        ("Phantom Monster", 4),
        ("Unsummon", 4),
        ("Counterspell", 4),
        ("Unstable Mutation", 4),
        ("Crystal Rod", 4),
    ],
};

/// Every deck this experiment can seat, in a stable order.
pub const ALL: &[&Deck] = &[
    &VANILLA_WHITE,
    &VANILLA_GREEN,
    &WOODLAND_SCOUT,
    &FORD_SENTINEL,
    &RIVER_SCOUT,
    &KEEP_WOLF,
    &MOSS_WOLF,
    &MERFOLK_SHAMAN,
    &GOBLIN_RAIDER,
    &ELEMENTALIST,
];

/// The eight Revised monster recipes, the roster a per-deck program targets.
pub const MONSTERS: &[&Deck] = &[
    &WOODLAND_SCOUT,
    &FORD_SENTINEL,
    &RIVER_SCOUT,
    &KEEP_WOLF,
    &MOSS_WOLF,
    &MERFOLK_SHAMAN,
    &GOBLIN_RAIDER,
    &ELEMENTALIST,
];

/// The fifty-five original Shandalar opponents.
pub use super::decks_shandalar::ALL as SHANDALAR;

/// A roster name nothing answers to.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct UnknownRoster {
    pub name: String,
}

impl std::fmt::Display for UnknownRoster {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(
            formatter,
            "unknown roster {}; use monsters, shandalar or all",
            self.name
        )
    }
}

impl std::error::Error for UnknownRoster {}

/// A named roster, chosen on the command line or by `VIZIER_LEARN_ROSTER`.
///
/// `monsters` is the eight Revised recipes every recorded result so far was
/// measured on, and stays the default for that reason. `shandalar` is the
/// fifty-five originals, which the September 2026 card work made resolvable
/// and which are the variety a leaf value has to price if it is to
/// generalize past the roster it was fitted on.
///
/// # Errors
/// Names the rosters there are.
pub fn roster(name: &str) -> Result<&'static [&'static Deck], UnknownRoster> {
    match name {
        "monsters" => Ok(MONSTERS),
        "shandalar" => Ok(SHANDALAR),
        "all" => Ok(ALL),
        other => Err(UnknownRoster {
            name: other.to_owned(),
        }),
    }
}

/// Looks a deck up by its name.
#[must_use]
pub fn by_name(name: &str) -> Option<&'static Deck> {
    ALL.iter()
        .chain(SHANDALAR.iter())
        .copied()
        .find(|deck| deck.name == name)
}

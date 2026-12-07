//! The original Shandalar opponent decks, as the Adventure repository
//! authors them in `src/content/shandalar-opponents.ts` on branch
//! `codex/original-shandalar-monsters`.
//!
//! Generated from that file rather than typed: fifty-five decks is too many
//! to keep by hand in step with their source, and the point of them is that
//! they are the originals. Only digital-only Astral cards are substituted
//! there; nothing is adapted here.
//!
//! Every one of them resolves against the pinned supported playtest pack,
//! which is what the September 2026 card work bought. They are far more
//! varied than the eight Revised recipes: five colours, artifacts, power
//! cards and decks built around one theme rather than around a curve, which
//! is the variety a leaf value has to price if it is to generalize past the
//! roster it was fitted on.
//!
//! Levels and starting life are carried for selection and are not used by
//! the learning harness, which seats every deck at the engine's own twenty.

use super::decks::Deck;

/// Aga Galneer — level 6, 61 cards, B/W/G.
pub static AGA_GALNEER: Deck = Deck {
    name: "aga-galneer",
    cards: &[
        ("Swamp", 8),
        ("Forest", 6),
        ("Plains", 8),
        ("Sol Ring", 1),
        ("City of Brass", 2),
        ("Unholy Strength", 2),
        ("Erg Raiders", 2),
        ("El-Hajjâj", 2),
        ("Healing Salve", 2),
        ("Stream of Life", 2),
        ("Onulet", 3),
        ("Greed", 2),
        ("Ashes to Ashes", 2),
        ("Jade Monolith", 2),
        ("Spirit Link", 3),
        ("Serra Angel", 2),
        ("Sengir Vampire", 2),
        ("Giant Growth", 2),
        ("Giant Spider", 2),
        ("Fungusaur", 2),
        ("Savannah Lions", 2),
        ("Hurricane", 2),
    ],
};

/// Alt-A-Kesh — level 6, 62 cards, B/G/U.
pub static ALT_A_KESH: Deck = Deck {
    name: "alt-a-kesh",
    cards: &[
        ("Forest", 7),
        ("Swamp", 7),
        ("Island", 7),
        ("City of Brass", 4),
        ("Untamed Wilds", 2),
        ("Wall of Ice", 2),
        ("Wall of Bone", 2),
        ("Wall of Air", 2),
        ("Birds of Paradise", 2),
        ("Bog Imp", 2),
        ("Cockatrice", 2),
        ("Mahamoti Djinn", 2),
        ("Phantasmal Forces", 2),
        ("Scryb Sprites", 2),
        ("Vampire Bats", 2),
        ("Zephyr Falcon", 2),
        ("Phantom Monster", 2),
        ("Junún Efreet", 2),
        ("Lord of the Pit", 2),
        ("Energy Flux", 2),
        ("Stream of Life", 2),
        ("Ancestral Recall", 1),
        ("Time Walk", 1),
        ("Timetwister", 1),
    ],
};

/// Ape Lord — level 7, 60 cards, G/R.
pub static APE_LORD: Deck = Deck {
    name: "ape-lord",
    cards: &[
        ("Forest", 12),
        ("Mountain", 10),
        ("Mana Vault", 2),
        ("Birds of Paradise", 4),
        ("Llanowar Elves", 4),
        ("Detonate", 1),
        ("Winter Blast", 4),
        ("Killer Bees", 4),
        ("Shivan Dragon", 2),
        ("Craw Wurm", 2),
        ("Dragon Engine", 2),
        ("Stream of Life", 3),
        ("Fireball", 3),
        ("Disintegrate", 3),
        ("Firebreathing", 4),
    ],
};

/// Arch Angel — level 8, 57 cards, W.
pub static ARCH_ANGEL: Deck = Deck {
    name: "arch-angel",
    cards: &[
        ("Plains", 22),
        ("Mana Vault", 2),
        ("Wrath of God", 4),
        ("Soul Net", 4),
        ("Mishra's Factory", 4),
        ("The Hive", 4),
        ("Serra Angel", 4),
        ("Onulet", 4),
        ("Osai Vultures", 4),
        ("Tetravus", 4),
        ("Swords to Plowshares", 1),
    ],
};

/// Arzakon — level 12, 138 cards, R/B/G/W/U.
pub static ARZAKON: Deck = Deck {
    name: "arzakon",
    cards: &[
        ("Hurr Jackal", 2),
        ("Forest", 6),
        ("Mountain", 6),
        ("Mox Emerald", 1),
        ("Mox Jet", 1),
        ("Mox Pearl", 1),
        ("Mox Ruby", 1),
        ("Mox Sapphire", 1),
        ("Swamp", 6),
        ("Plains", 6),
        ("Island", 6),
        ("City of Brass", 4),
        ("Elvish Archers", 2),
        ("Erg Raiders", 2),
        ("Grizzly Bears", 2),
        ("Mesa Pegasus", 2),
        ("Pikemen", 2),
        ("Samite Healer", 2),
        ("Savannah Lions", 2),
        ("Will-o'-the-Wisp", 2),
        ("Zephyr Falcon", 2),
        ("Wall of Dust", 2),
        ("Ancestral Recall", 1),
        ("Berserk", 1),
        ("Regrowth", 1),
        ("Time Walk", 1),
        ("Timetwister", 1),
        ("Wheel of Fortune", 1),
        ("Sol Ring", 1),
        ("Braingeyser", 1),
        ("Animate Dead", 2),
        ("Blood Lust", 2),
        ("Circle of Protection: Artifacts", 1),
        ("Circle of Protection: Black", 1),
        ("Circle of Protection: Blue", 1),
        ("Circle of Protection: Green", 1),
        ("Circle of Protection: Red", 1),
        ("Circle of Protection: White", 1),
        ("Desert Twister", 2),
        ("Disintegrate", 2),
        ("Fog", 2),
        ("Giant Growth", 2),
        ("Giant Strength", 2),
        ("Howl from Beyond", 2),
        ("Immolation", 2),
        ("Lightning Bolt", 2),
        ("Mind Twist", 1),
        ("Paralyze", 2),
        ("Power Sink", 2),
        ("Pyrotechnics", 2),
        ("Raise Dead", 2),
        ("Siren's Call", 2),
        ("Spirit Link", 2),
        ("Mishra's Factory", 4),
        ("Aladdin's Ring", 1),
        ("Black Mana Battery", 1),
        ("Blue Mana Battery", 1),
        ("Brass Man", 2),
        ("Clockwork Avian", 1),
        ("Clockwork Beast", 1),
        ("Colossus of Sardia", 1),
        ("Dancing Scimitar", 1),
        ("Diabolic Machine", 1),
        ("Fellwar Stone", 4),
        ("Green Mana Battery", 1),
        ("Grapeshot Catapult", 1),
        ("Obsianus Golem", 1),
        ("Shapeshifter", 1),
        ("Tetravus", 1),
        ("The Hive", 2),
        ("Triskelion", 1),
        ("Urza's Avenger", 1),
        ("White Mana Battery", 1),
        ("Red Mana Battery", 1),
        ("Mishra's Workshop", 1),
    ],
};

/// Astral Visionary — level 11, 59 cards, U.
pub static ASTRAL_VISIONARY: Deck = Deck {
    name: "astral-visionary",
    cards: &[
        ("Island", 24),
        ("Counterspell", 4),
        ("Ancestral Recall", 1),
        ("Time Walk", 1),
        ("Timetwister", 1),
        ("Copy Artifact", 1),
        ("Leviathan", 4),
        ("Stasis", 4),
        ("Mox Sapphire", 1),
        ("Black Lotus", 1),
        ("Twiddle", 2),
        ("Yotian Soldier", 4),
        ("Howling Mine", 4),
        ("Zephyr Falcon", 4),
        ("Unstable Mutation", 3),
    ],
};

/// Azaar - Lichlord — level 11, 61 cards, B.
pub static AZAAR_LICHLORD: Deck = Deck {
    name: "azaar-lichlord",
    cards: &[
        ("Swamp", 22),
        ("Dark Ritual", 4),
        ("Sol Ring", 1),
        ("Mox Jet", 1),
        ("Black Lotus", 1),
        ("Black Vise", 1),
        ("Mind Twist", 1),
        ("Drain Life", 4),
        ("Hypnotic Specter", 4),
        ("Sengir Vampire", 4),
        ("Tetravus", 3),
        ("Lord of the Pit", 2),
        ("Greed", 2),
        ("Will-o'-the-Wisp", 3),
        ("Gloom", 1),
        ("Bog Imp", 3),
        ("Howl from Beyond", 4),
    ],
};

/// Beast Master — level 8, 57 cards, G.
pub static BEAST_MASTER: Deck = Deck {
    name: "beast-master",
    cards: &[
        ("Forest", 21),
        ("Birds of Paradise", 2),
        ("Timber Wolves", 4),
        ("Nafs Asp", 4),
        ("Grizzly Bears", 4),
        ("Stream of Life", 2),
        ("Aspect of Wolf", 4),
        ("Tracker", 4),
        ("Durkwood Boars", 2),
        ("Giant Growth", 4),
        ("Web", 2),
        ("Untamed Wilds", 2),
        ("Giant Spider", 2),
    ],
};

/// Centaur Shaman — level 7, 57 cards, G/B.
pub static CENTAUR_SHAMAN: Deck = Deck {
    name: "centaur-shaman",
    cards: &[
        ("Forest", 11),
        ("Swamp", 11),
        ("Paralyze", 3),
        ("Wanderlust", 4),
        ("Warp Artifact", 4),
        ("Stream of Life", 2),
        ("Cursed Land", 4),
        ("Birds of Paradise", 2),
        ("Cockatrice", 3),
        ("Onulet", 4),
        ("Dark Ritual", 2),
        ("Carrion Ants", 2),
        ("Pestilence", 1),
        ("Whirling Dervish", 4),
    ],
};

/// Centaur Warchief — level 7, 57 cards, W/R.
pub static CENTAUR_WARCHIEF: Deck = Deck {
    name: "centaur-warchief",
    cards: &[
        ("Plains", 12),
        ("Mountain", 12),
        ("Serra Angel", 4),
        ("Yotian Soldier", 4),
        ("Wall of Swords", 2),
        ("Smoke", 3),
        ("Eternal Warrior", 2),
        ("Lightning Bolt", 2),
        ("Healing Salve", 2),
        ("Kismet", 3),
        ("Colossus of Sardia", 2),
        ("Cave People", 2),
        ("Ali Baba", 2),
        ("Dragon Whelp", 2),
        ("Savannah Lions", 2),
        ("Land Tax", 1),
    ],
};

/// Cleric — level 1, 57 cards, W.
pub static CLERIC: Deck = Deck {
    name: "cleric",
    cards: &[
        ("Plains", 21),
        ("Swords to Plowshares", 2),
        ("Disenchant", 2),
        ("Holy Strength", 4),
        ("Holy Armor", 3),
        ("Meekstone", 3),
        ("Benalish Hero", 4),
        ("Mesa Pegasus", 4),
        ("Samite Healer", 2),
        ("Savannah Lions", 2),
        ("Amrou Kithkin", 4),
        ("Pikemen", 2),
        ("Tawnos's Weaponry", 4),
    ],
};

/// Conjurer — level 3, 57 cards, U.
pub static CONJURER: Deck = Deck {
    name: "conjurer",
    cards: &[
        ("Island", 22),
        ("Fellwar Stone", 2),
        ("Prodigal Sorcerer", 4),
        ("Pirate Ship", 4),
        ("Wall of Water", 2),
        ("Wall of Air", 2),
        ("Counterspell", 2),
        ("Steal Artifact", 2),
        ("Animate Artifact", 2),
        ("Unsummon", 2),
        ("Rod of Ruin", 4),
        ("Aladdin's Ring", 2),
        ("Apprentice Wizard", 4),
        ("Jayemdae Tome", 3),
    ],
};

/// Crag Hydra — level 8, 57 cards, R.
pub static CRAG_HYDRA: Deck = Deck {
    name: "crag-hydra",
    cards: &[
        ("Mountain", 22),
        ("Mana Flare", 4),
        ("Power Surge", 4),
        ("Fireball", 4),
        ("Lightning Bolt", 2),
        ("Inferno", 4),
        ("Onulet", 4),
        ("Wall of Fire", 4),
        ("Disintegrate", 4),
        ("Detonate", 1),
        ("Soul Net", 2),
        ("Shivan Dragon", 2),
    ],
};

/// Crusader — level 3, 59 cards, W.
pub static CRUSADER: Deck = Deck {
    name: "crusader",
    cards: &[
        ("Plains", 22),
        ("Crusade", 4),
        ("Castle", 4),
        ("Disenchant", 2),
        ("White Knight", 8),
        ("Eye for an Eye", 4),
        ("Morale", 2),
        ("Pikemen", 4),
        ("Battering Ram", 2),
        ("Dancing Scimitar", 2),
        ("Benalish Hero", 4),
        ("Swords to Plowshares", 1),
    ],
};

/// Dracur — level 9, 59 cards, G/R/B.
pub static DRACUR: Deck = Deck {
    name: "dracur",
    cards: &[
        ("Mountain", 5),
        ("Swamp", 5),
        ("Forest", 5),
        ("City of Brass", 3),
        ("Mox Emerald", 1),
        ("Mox Jet", 1),
        ("Mox Ruby", 1),
        ("Black Lotus", 1),
        ("Strip Mine", 2),
        ("Fellwar Stone", 2),
        ("Stone Rain", 4),
        ("Dingus Egg", 2),
        ("Fireball", 2),
        ("Disintegrate", 2),
        ("Lightning Bolt", 2),
        ("Mana Flare", 2),
        ("Blight", 2),
        ("Desert Twister", 2),
        ("Fissure", 3),
        ("Mind Twist", 1),
        ("Rag Man", 2),
        ("Hypnotic Specter", 4),
        ("Disrupting Scepter", 2),
        ("Wall of Dust", 3),
    ],
};

/// Druid — level 1, 59 cards, G.
pub static DRUID: Deck = Deck {
    name: "druid",
    cards: &[
        ("Forest", 20),
        ("Mishra's Factory", 4),
        ("Ley Druid", 3),
        ("Llanowar Elves", 3),
        ("Oasis", 2),
        ("Wooden Sphere", 3),
        ("Giant Growth", 4),
        ("Wanderlust", 3),
        ("Wall of Wood", 2),
        ("Nafs Asp", 2),
        ("Giant Spider", 2),
        ("Craw Wurm", 2),
        ("Ironroot Treefolk", 2),
        ("Instill Energy", 3),
        ("Killer Bees", 2),
        ("Durkwood Boars", 2),
    ],
};

/// Elementalist — level 4, 57 cards, U/R.
pub static ELEMENTALIST: Deck = Deck {
    name: "elementalist",
    cards: &[
        ("Mountain", 12),
        ("Island", 12),
        ("City of Brass", 2),
        ("Mana Vault", 2),
        ("Air Elemental", 3),
        ("Earth Elemental", 3),
        ("Fire Elemental", 3),
        ("Water Elemental", 3),
        ("Wall of Air", 1),
        ("Wall of Water", 1),
        ("Wall of Fire", 1),
        ("Wall of Stone", 1),
        ("Earthquake", 3),
        ("Fireball", 3),
        ("Drain Power", 2),
        ("Lightning Bolt", 2),
        ("Unstable Mutation", 2),
        ("Energy Flux", 1),
    ],
};

/// Elvish Magi — level 2, 57 cards, G.
pub static ELVISH_MAGI: Deck = Deck {
    name: "elvish-magi",
    cards: &[
        ("Forest", 22),
        ("Elvish Archers", 4),
        ("Giant Spider", 4),
        ("Elven Riders", 4),
        ("Llanowar Elves", 4),
        ("Jayemdae Tome", 2),
        ("War Mammoth", 4),
        ("Winter Blast", 4),
        ("Hurricane", 4),
        ("Stream of Life", 4),
        ("Untamed Wilds", 1),
    ],
};

/// Enchantress — level 3, 59 cards, G.
pub static ENCHANTRESS: Deck = Deck {
    name: "enchantress",
    cards: &[
        ("Forest", 22),
        ("Llanowar Elves", 4),
        ("Verduran Enchantress", 3),
        ("Cockatrice", 3),
        ("Thicket Basilisk", 3),
        ("Durkwood Boars", 2),
        ("Ivory Tower", 1),
        ("Lure", 3),
        ("Web", 2),
        ("Regeneration", 3),
        ("Living Artifact", 3),
        ("Aspect of Wolf", 4),
        ("Wild Growth", 2),
        ("Coral Helm", 2),
        ("Instill Energy", 2),
    ],
};

/// Forest Dragon — level 5, 58 cards, G.
pub static FOREST_DRAGON: Deck = Deck {
    name: "forest-dragon",
    cards: &[
        ("Forest", 22),
        ("Craw Wurm", 4),
        ("Cockatrice", 4),
        ("Thicket Basilisk", 4),
        ("Desert Twister", 3),
        ("Stream of Life", 2),
        ("Lure", 4),
        ("Regeneration", 2),
        ("Untamed Wilds", 4),
        ("Llanowar Elves", 4),
        ("Living Lands", 3),
        ("Sandstorm", 2),
    ],
};

/// Fungus Master — level 4, 57 cards, G/U.
pub static FUNGUS_MASTER: Deck = Deck {
    name: "fungus-master",
    cards: &[
        ("Forest", 11),
        ("Island", 11),
        ("Prodigal Sorcerer", 4),
        ("Fungusaur", 4),
        ("Ironroot Treefolk", 3),
        ("Wall of Brambles", 2),
        ("Rod of Ruin", 4),
        ("Carnivorous Plant", 2),
        ("Untamed Wilds", 2),
        ("Wild Growth", 2),
        ("Wall of Wood", 2),
        ("Oasis", 2),
        ("Regeneration", 4),
        ("Unsummon", 4),
    ],
};

/// Goblin Warlord — level 5, 57 cards, R.
pub static GOBLIN_WARLORD: Deck = Deck {
    name: "goblin-warlord",
    cards: &[
        ("Mountain", 21),
        ("Orcish Oriflamme", 4),
        ("Helm of Chatzuk", 4),
        ("Goblin King", 8),
        ("Goblin Balloon Brigade", 4),
        ("Mons's Goblin Raiders", 4),
        ("Keldon Warlord", 4),
        ("Tawnos's Weaponry", 2),
        ("Immolation", 2),
        ("Giant Strength", 4),
    ],
};

/// Great Druid — level 11, 57 cards, G.
pub static GREAT_DRUID: Deck = Deck {
    name: "great-druid",
    cards: &[
        ("Forest", 22),
        ("Llanowar Elves", 3),
        ("Gaea's Liege", 3),
        ("Birds of Paradise", 3),
        ("Aspect of Wolf", 4),
        ("Instill Energy", 3),
        ("Living Lands", 2),
        ("Stream of Life", 3),
        ("Untamed Wilds", 3),
        ("Killer Bees", 4),
        ("Jayemdae Tome", 3),
        ("Living Artifact", 2),
        ("Verduran Enchantress", 2),
    ],
};

/// Guardian of the Tusk — level 4, 60 cards, G/W.
pub static GUARDIAN_OF_THE_TUSK: Deck = Deck {
    name: "guardian-of-the-tusk",
    cards: &[
        ("Forest", 12),
        ("Plains", 12),
        ("Birds of Paradise", 4),
        ("Giant Growth", 4),
        ("Holy Strength", 4),
        ("Desert Twister", 2),
        ("War Mammoth", 4),
        ("Savannah Lions", 3),
        ("Elder Land Wurm", 2),
        ("Tundra Wolves", 3),
        ("Timber Wolves", 3),
        ("Force of Nature", 2),
        ("Divine Transformation", 2),
        ("Colossus of Sardia", 2),
        ("Berserk", 1),
    ],
};

/// High Priest — level 10, 61 cards, W.
pub static HIGH_PRIEST: Deck = Deck {
    name: "high-priest",
    cards: &[
        ("Plains", 22),
        ("Armageddon", 4),
        ("Dingus Egg", 3),
        ("Healing Salve", 4),
        ("Mesa Pegasus", 4),
        ("Savannah Lions", 4),
        ("Fellwar Stone", 2),
        ("Holy Strength", 2),
        ("Balance", 1),
        ("White Mana Battery", 2),
        ("White Knight", 4),
        ("Tundra Wolves", 4),
        ("Disenchant", 2),
        ("Righteousness", 3),
    ],
};

/// Kiska-Ra — level 9, 66 cards, G/W/U.
pub static KISKA_RA: Deck = Deck {
    name: "kiska-ra",
    cards: &[
        ("Plains", 6),
        ("Island", 6),
        ("Forest", 6),
        ("City of Brass", 3),
        ("Mox Emerald", 1),
        ("Mox Pearl", 1),
        ("Mox Sapphire", 1),
        ("Savannah Lions", 2),
        ("Giant Tortoise", 2),
        ("Elvish Archers", 2),
        ("Scryb Sprites", 2),
        ("Zephyr Falcon", 2),
        ("Tundra Wolves", 2),
        ("Timber Wolves", 2),
        ("Samite Healer", 2),
        ("Birds of Paradise", 2),
        ("Pikemen", 2),
        ("Unstable Mutation", 3),
        ("Giant Growth", 3),
        ("Holy Strength", 3),
        ("Tawnos's Weaponry", 4),
        ("Control Magic", 2),
        ("Desert Twister", 2),
        ("Ancestral Recall", 1),
        ("Time Walk", 1),
        ("Timetwister", 1),
        ("Braingeyser", 1),
        ("Regrowth", 1),
    ],
};

/// Kzzy'n - The Dragon Lord — level 11, 64 cards, R/G/W.
pub static KZZY_N_THE_DRAGON_LORD: Deck = Deck {
    name: "kzzy-n-the-dragon-lord",
    cards: &[
        ("Mountain", 18),
        ("Forest", 2),
        ("Plains", 2),
        ("City of Brass", 4),
        ("Birds of Paradise", 4),
        ("Fellwar Stone", 2),
        ("Mana Flare", 2),
        ("Disenchant", 2),
        ("Lightning Bolt", 4),
        ("Shivan Dragon", 4),
        ("Dragon Whelp", 4),
        ("Dragon Engine", 2),
        ("Cockatrice", 2),
        ("Serra Angel", 2),
        ("Celestial Prism", 2),
        ("Craw Wurm", 2),
        ("Elder Land Wurm", 2),
        ("Ivory Tower", 1),
        ("Winds of Change", 3),
    ],
};

/// Lord of Fate — level 7, 57 cards, W/B.
pub static LORD_OF_FATE: Deck = Deck {
    name: "lord-of-fate",
    cards: &[
        ("Plains", 11),
        ("Swamp", 11),
        ("Dark Ritual", 2),
        ("Castle", 3),
        ("Healing Salve", 3),
        ("Holy Strength", 3),
        ("Unholy Strength", 3),
        ("Yotian Soldier", 4),
        ("Serra Angel", 4),
        ("Osai Vultures", 3),
        ("Pestilence", 3),
        ("Breeding Pit", 2),
        ("Drudge Skeletons", 3),
        ("Divine Transformation", 2),
    ],
};

/// Mandurang — level 9, 57 cards, R/B/U.
pub static MANDURANG: Deck = Deck {
    name: "mandurang",
    cards: &[
        ("Carrion Ants", 2),
        ("Zephyr Falcon", 4),
        ("Will-o'-the-Wisp", 4),
        ("Dancing Scimitar", 4),
        ("Ornithopter", 4),
        ("Celestial Prism", 2),
        ("Mountain", 6),
        ("Swamp", 6),
        ("Island", 6),
        ("Mox Ruby", 1),
        ("Mox Jet", 1),
        ("Mox Sapphire", 1),
        ("Jayemdae Tome", 2),
        ("Giant Strength", 4),
        ("Unstable Mutation", 4),
        ("Unholy Strength", 4),
        ("Braingeyser", 1),
        ("Blood Lust", 1),
    ],
};

/// Merfolk Shaman — level 2, 60 cards, U.
pub static MERFOLK_SHAMAN: Deck = Deck {
    name: "merfolk-shaman",
    cards: &[
        ("Island", 22),
        ("Merfolk of the Pearl Trident", 4),
        ("Lord of Atlantis", 4),
        ("Segovian Leviathan", 4),
        ("Unstable Mutation", 4),
        ("Phantasmal Terrain", 4),
        ("Pirate Ship", 3),
        ("Sea Serpent", 3),
        ("Island Fish Jasconius", 2),
        ("Magical Hack", 3),
        ("Lifetap", 3),
        ("Unsummon", 4),
    ],
};

/// Mind Stealer — level 4, 59 cards, U/B.
pub static MIND_STEALER: Deck = Deck {
    name: "mind-stealer",
    cards: &[
        ("Swamp", 11),
        ("Island", 11),
        ("Hypnotic Specter", 3),
        ("Sengir Vampire", 4),
        ("Will-o'-the-Wisp", 3),
        ("Control Magic", 4),
        ("Steal Artifact", 2),
        ("Unholy Strength", 4),
        ("Siren's Call", 2),
        ("Mind Twist", 1),
        ("Phantasmal Forces", 2),
        ("Phantom Monster", 2),
        ("Drain Power", 2),
        ("Fellwar Stone", 2),
        ("Junún Efreet", 2),
        ("Animate Dead", 4),
    ],
};

/// Necromancer — level 10, 57 cards, B.
pub static NECROMANCER: Deck = Deck {
    name: "necromancer",
    cards: &[
        ("Swamp", 22),
        ("Dark Ritual", 2),
        ("Evil Presence", 1),
        ("Unholy Strength", 2),
        ("Drain Life", 2),
        ("Scathe Zombies", 4),
        ("Zombie Master", 4),
        ("Bog Wraith", 4),
        ("Wall of Bone", 2),
        ("Lost Soul", 4),
        ("Bad Moon", 2),
        ("Raise Dead", 2),
        ("Breeding Pit", 2),
        ("Animate Dead", 2),
        ("Cosmic Horror", 2),
    ],
};

/// Nether Fiend — level 8, 58 cards, B.
pub static NETHER_FIEND: Deck = Deck {
    name: "nether-fiend",
    cards: &[
        ("Swamp", 20),
        ("Soul Net", 2),
        ("The Hive", 4),
        ("Animate Dead", 4),
        ("Nether Shadow", 4),
        ("Lord of the Pit", 4),
        ("Erg Raiders", 3),
        ("Black Knight", 4),
        ("Frozen Shade", 2),
        ("Mishra's Factory", 4),
        ("Junún Efreet", 2),
        ("Kormus Bell", 2),
        ("Xenic Poltergeist", 3),
    ],
};

/// Paladin — level 5, 57 cards, U/W.
pub static PALADIN: Deck = Deck {
    name: "paladin",
    cards: &[
        ("Plains", 18),
        ("Island", 6),
        ("Northern Paladin", 4),
        ("White Knight", 4),
        ("Benalish Hero", 2),
        ("Holy Strength", 4),
        ("Disenchant", 1),
        ("Red Ward", 2),
        ("Angry Mob", 4),
        ("Sleight of Mind", 2),
        ("Magical Hack", 2),
        ("Karma", 3),
        ("Circle of Protection: Black", 2),
        ("Swords to Plowshares", 1),
        ("Segovian Leviathan", 2),
    ],
};

/// Priestess — level 2, 60 cards, W.
pub static PRIESTESS: Deck = Deck {
    name: "priestess",
    cards: &[
        ("Plains", 23),
        ("Animate Wall", 4),
        ("Reverse Damage", 2),
        ("Healing Salve", 3),
        ("Ivory Cup", 3),
        ("Wall of Swords", 4),
        ("Wall of Spears", 4),
        ("Spirit Link", 3),
        ("Pikemen", 2),
        ("Fortified Area", 2),
        ("Benalish Hero", 2),
        ("Blessing", 2),
        ("Mesa Pegasus", 2),
        ("Castle", 2),
        ("Elder Land Wurm", 2),
    ],
};

/// Prismat — level 9, 62 cards, G/W/R.
pub static PRISMAT: Deck = Deck {
    name: "prismat",
    cards: &[
        ("Mountain", 7),
        ("Plains", 6),
        ("Forest", 6),
        ("Mox Emerald", 1),
        ("Mox Pearl", 1),
        ("Mox Ruby", 1),
        ("Fellwar Stone", 2),
        ("Black Lotus", 1),
        ("Sol Ring", 1),
        ("Wrath of God", 2),
        ("Hurricane", 4),
        ("Earthquake", 4),
        ("Inferno", 4),
        ("Healing Salve", 4),
        ("Stream of Life", 3),
        ("Disenchant", 2),
        ("Detonate", 2),
        ("Living Artifact", 4),
        ("Reverse Damage", 2),
        ("Onulet", 4),
        ("Ivory Tower", 1),
    ],
};

/// Queltosh — level 6, 57 cards, W/U/R.
pub static QUELTOSH: Deck = Deck {
    name: "queltosh",
    cards: &[
        ("Island", 8),
        ("Plains", 8),
        ("Mountain", 8),
        ("Eye for an Eye", 1),
        ("Pikemen", 1),
        ("Mesa Pegasus", 1),
        ("Serra Angel", 1),
        ("Spirit Link", 1),
        ("White Knight", 1),
        ("Ancestral Recall", 1),
        ("Control Magic", 1),
        ("Giant Tortoise", 1),
        ("Mahamoti Djinn", 1),
        ("Prodigal Sorcerer", 1),
        ("Time Elemental", 1),
        ("Unstable Mutation", 1),
        ("Black Vise", 1),
        ("Candelabra of Tawnos", 1),
        ("Clockwork Avian", 1),
        ("Urza's Avenger", 1),
        ("Wall of Dust", 1),
        ("Feedback", 1),
        ("Fireball", 1),
        ("Land Tax", 1),
        ("Lightning Bolt", 1),
        ("Disenchant", 1),
        ("Zephyr Falcon", 1),
        ("Counterspell", 1),
        ("Power Sink", 1),
        ("Spell Blast", 1),
        ("Brass Man", 1),
        ("Wall of Air", 1),
        ("Phantasmal Forces", 1),
        ("Fire Elemental", 1),
        ("Phantom Monster", 1),
        ("The Hive", 1),
    ],
};

/// Sainted One — level 11, 57 cards, W.
pub static SAINTED_ONE: Deck = Deck {
    name: "sainted-one",
    cards: &[
        ("Plains", 22),
        ("Mox Pearl", 1),
        ("Sol Ring", 1),
        ("Black Lotus", 1),
        ("Mishra's Workshop", 1),
        ("White Mana Battery", 2),
        ("Serra Angel", 2),
        ("Personal Incarnation", 2),
        ("White Knight", 6),
        ("Blessing", 2),
        ("Balance", 1),
        ("Dingus Egg", 3),
        ("Circle of Protection: Artifacts", 4),
        ("Armageddon Clock", 3),
        ("Bottle of Suleiman", 3),
        ("Armageddon", 3),
    ],
};

/// Saltrem Tor — level 6, 60 cards, U/G/R.
pub static SALTREM_TOR: Deck = Deck {
    name: "saltrem-tor",
    cards: &[
        ("Mountain", 6),
        ("Island", 6),
        ("Forest", 11),
        ("Birds of Paradise", 3),
        ("Giant Strength", 3),
        ("Web", 2),
        ("Unstable Mutation", 3),
        ("Regeneration", 2),
        ("Eternal Warrior", 2),
        ("Giant Tortoise", 2),
        ("Prodigal Sorcerer", 3),
        ("Crimson Manticore", 3),
        ("Fungusaur", 2),
        ("Timber Wolves", 2),
        ("Verduran Enchantress", 2),
        ("Whirling Dervish", 2),
        ("Siren's Call", 2),
        ("Control Magic", 2),
        ("Fireball", 2),
    ],
};

/// Sea Drake — level 5, 57 cards, U.
pub static SEA_DRAKE: Deck = Deck {
    name: "sea-drake",
    cards: &[
        ("Island", 22),
        ("Island Fish Jasconius", 2),
        ("Water Elemental", 2),
        ("Sea Serpent", 4),
        ("Siren's Call", 4),
        ("Creature Bond", 4),
        ("Mana Vault", 2),
        ("Jump", 4),
        ("Phantasmal Terrain", 4),
        ("Segovian Leviathan", 4),
        ("Giant Tortoise", 4),
        ("Leviathan", 1),
    ],
};

/// Sedge Beast — level 4, 57 cards, B/R.
pub static SEDGE_BEAST: Deck = Deck {
    name: "sedge-beast",
    cards: &[
        ("Mountain", 10),
        ("Swamp", 10),
        ("Strip Mine", 4),
        ("Dancing Scimitar", 2),
        ("Uthden Troll", 4),
        ("Stone Rain", 4),
        ("Blight", 4),
        ("Fissure", 4),
        ("Erg Raiders", 4),
        ("Ironclaw Orcs", 4),
        ("Cyclopean Mummy", 4),
        ("Diabolic Machine", 2),
        ("Immolation", 1),
    ],
};

/// Seer — level 1, 60 cards, U.
pub static SEER: Deck = Deck {
    name: "seer",
    cards: &[
        ("Island", 22),
        ("Drain Power", 3),
        ("Crystal Rod", 4),
        ("Counterspell", 2),
        ("Unsummon", 4),
        ("Zephyr Falcon", 4),
        ("Ghost Ship", 4),
        ("Unstable Mutation", 4),
        ("Time Elemental", 2),
        ("Tetravus", 3),
        ("Triskelion", 3),
        ("Hurkyl's Recall", 2),
        ("Ornithopter", 3),
    ],
};

/// Shapeshifter — level 8, 62 cards, U.
pub static SHAPESHIFTER: Deck = Deck {
    name: "shapeshifter",
    cards: &[
        ("Island", 20),
        ("Mishra's Factory", 4),
        ("Unsummon", 4),
        ("Control Magic", 2),
        ("Hurkyl's Recall", 4),
        ("Shapeshifter", 3),
        ("Primal Clay", 4),
        ("Mana Vault", 3),
        ("Fellwar Stone", 2),
        ("Apprentice Wizard", 3),
        ("Backfire", 2),
        ("Ivory Tower", 1),
        ("Unstable Mutation", 4),
        ("Urza's Avenger", 3),
        ("Triskelion", 3),
    ],
};

/// Sorcerer — level 2, 57 cards, R.
pub static SORCERER: Deck = Deck {
    name: "sorcerer",
    cards: &[
        ("Mountain", 20),
        ("Manabarbs", 4),
        ("Goblin Balloon Brigade", 4),
        ("Brass Man", 3),
        ("Mons's Goblin Raiders", 4),
        ("Ali Baba", 3),
        ("Hurr Jackal", 3),
        ("Sisters of the Flame", 4),
        ("Winds of Change", 4),
        ("Lightning Bolt", 4),
        ("Giant Strength", 4),
    ],
};

/// Sorceress — level 1, 57 cards, R.
pub static SORCERESS: Deck = Deck {
    name: "sorceress",
    cards: &[
        ("Mountain", 23),
        ("Iron Star", 3),
        ("Firebreathing", 4),
        ("Hurr Jackal", 4),
        ("Bird Maiden", 4),
        ("Dwarven Warriors", 4),
        ("Hurloon Minotaur", 2),
        ("Dragon Whelp", 2),
        ("Blood Lust", 4),
        ("Ball Lightning", 3),
        ("Meekstone", 2),
        ("The Brute", 2),
    ],
};

/// Summoner — level 10, 57 cards, G/W.
pub static SUMMONER: Deck = Deck {
    name: "summoner",
    cards: &[
        ("Forest", 20),
        ("Plains", 4),
        ("Colossus of Sardia", 2),
        ("Birds of Paradise", 4),
        ("Lifelace", 4),
        ("Channel", 1),
        ("Circle of Protection: Green", 3),
        ("Hurricane", 4),
        ("War Mammoth", 4),
        ("Force of Nature", 3),
        ("Disenchant", 2),
        ("Healing Salve", 2),
        ("Radjan Spirit", 4),
    ],
};

/// Thought Invoker — level 10, 57 cards, U.
pub static THOUGHT_INVOKER: Deck = Deck {
    name: "thought-invoker",
    cards: &[
        ("Island", 22),
        ("Giant Tortoise", 4),
        ("Psychic Venom", 4),
        ("Mana Short", 3),
        ("Drain Power", 3),
        ("Control Magic", 2),
        ("Power Sink", 3),
        ("Power Leak", 3),
        ("Ghost Ship", 4),
        ("Energy Flux", 2),
        ("Phantom Monster", 4),
        ("Time Elemental", 2),
        ("Mahamoti Djinn", 1),
    ],
};

/// Troll Shaman — level 3, 57 cards, R.
pub static TROLL_SHAMAN: Deck = Deck {
    name: "troll-shaman",
    cards: &[
        ("Mountain", 22),
        ("Strip Mine", 2),
        ("Lightning Bolt", 2),
        ("Conservator", 2),
        ("Fireball", 3),
        ("Stone Giant", 4),
        ("Hill Giant", 4),
        ("Gray Ogre", 2),
        ("Uthden Troll", 4),
        ("The Brute", 3),
        ("Eternal Warrior", 3),
        ("Hurloon Minotaur", 2),
        ("Oasis", 2),
        ("Dancing Scimitar", 2),
    ],
};

/// Undead Knight — level 2, 57 cards, B.
pub static UNDEAD_KNIGHT: Deck = Deck {
    name: "undead-knight",
    cards: &[
        ("Swamp", 22),
        ("Howl from Beyond", 3),
        ("Unholy Strength", 3),
        ("Bad Moon", 4),
        ("Flying Carpet", 2),
        ("Black Knight", 4),
        ("Drudge Skeletons", 2),
        ("Scathe Zombies", 2),
        ("Frozen Shade", 2),
        ("Fear", 2),
        ("Spirit Shackle", 2),
        ("Lost Soul", 2),
        ("El-Hajjâj", 3),
        ("Marsh Gas", 2),
        ("Nightmare", 2),
    ],
};

/// Vampire Lord — level 5, 57 cards, B.
pub static VAMPIRE_LORD: Deck = Deck {
    name: "vampire-lord",
    cards: &[
        ("Swamp", 22),
        ("Dark Ritual", 4),
        ("Mana Vault", 3),
        ("Animate Dead", 4),
        ("Weakness", 4),
        ("Sengir Vampire", 4),
        ("Sorceress Queen", 4),
        ("Carrion Ants", 4),
        ("Vampire Bats", 4),
        ("Uncle Istvan", 2),
        ("Terror", 2),
    ],
};

/// War Mage — level 10, 57 cards, R.
pub static WAR_MAGE: Deck = Deck {
    name: "war-mage",
    cards: &[
        ("Mountain", 23),
        ("Mana Vault", 4),
        ("Fellwar Stone", 2),
        ("Lightning Bolt", 4),
        ("Fireball", 4),
        ("Earthquake", 4),
        ("Smoke", 2),
        ("Ball Lightning", 4),
        ("Disintegrate", 4),
        ("Mana Flare", 4),
        ("Aladdin's Ring", 2),
    ],
};

/// Warlock — level 3, 57 cards, B.
pub static WARLOCK: Deck = Deck {
    name: "warlock",
    cards: &[
        ("Swamp", 23),
        ("Dark Ritual", 4),
        ("Drain Life", 4),
        ("Howl from Beyond", 4),
        ("Hypnotic Specter", 4),
        ("El-Hajjâj", 4),
        ("Pit Scorpion", 4),
        ("Tawnos's Wand", 4),
        ("Frozen Shade", 2),
        ("Murk Dwellers", 4),
    ],
};

/// Whim — level 9, 62 cards, B/U/W.
pub static WHIM: Deck = Deck {
    name: "whim",
    cards: &[
        ("Island", 7),
        ("Plains", 6),
        ("Swamp", 6),
        ("Mox Jet", 1),
        ("Mox Pearl", 1),
        ("Mox Sapphire", 1),
        ("Black Lotus", 1),
        ("Psychic Venom", 4),
        ("Drain Power", 2),
        ("Twiddle", 2),
        ("Power Sink", 4),
        ("Royal Assassin", 4),
        ("Siren's Call", 2),
        ("Word of Binding", 2),
        ("Meekstone", 2),
        ("Yotian Soldier", 4),
        ("Serra Angel", 2),
        ("Shapeshifter", 2),
        ("Alabaster Potion", 1),
        ("Colossus of Sardia", 2),
        ("Carrion Ants", 2),
        ("Kismet", 2),
        ("Kormus Bell", 1),
        ("Braingeyser", 1),
    ],
};

/// Winged Stallion — level 7, 61 cards, W/U.
pub static WINGED_STALLION: Deck = Deck {
    name: "winged-stallion",
    cards: &[
        ("Plains", 12),
        ("Island", 12),
        ("Howling Mine", 3),
        ("Island Sanctuary", 3),
        ("Mesa Pegasus", 4),
        ("Phantasmal Forces", 2),
        ("Serra Angel", 2),
        ("Dancing Scimitar", 2),
        ("Magical Hack", 4),
        ("Karma", 2),
        ("Lifetap", 2),
        ("Psionic Entity", 4),
        ("Holy Armor", 3),
        ("Holy Strength", 3),
        ("Segovian Leviathan", 2),
        ("Disenchant", 1),
    ],
};

/// Witch — level 1, 59 cards, B.
pub static WITCH: Deck = Deck {
    name: "witch",
    cards: &[
        ("Swamp", 23),
        ("Throne of Bone", 3),
        ("Nevinyrral's Disk", 4),
        ("Wall of Bone", 2),
        ("Drudge Skeletons", 4),
        ("Will-o'-the-Wisp", 4),
        ("Greed", 2),
        ("Clay Statue", 3),
        ("Diabolic Machine", 3),
        ("Unholy Strength", 4),
        ("Dark Ritual", 2),
        ("Scavenging Ghoul", 3),
        ("Drain Life", 2),
    ],
};

/// Every Shandalar opponent, by identifier.
pub const ALL: &[&Deck] = &[
    &AGA_GALNEER,
    &ALT_A_KESH,
    &APE_LORD,
    &ARCH_ANGEL,
    &ARZAKON,
    &ASTRAL_VISIONARY,
    &AZAAR_LICHLORD,
    &BEAST_MASTER,
    &CENTAUR_SHAMAN,
    &CENTAUR_WARCHIEF,
    &CLERIC,
    &CONJURER,
    &CRAG_HYDRA,
    &CRUSADER,
    &DRACUR,
    &DRUID,
    &ELEMENTALIST,
    &ELVISH_MAGI,
    &ENCHANTRESS,
    &FOREST_DRAGON,
    &FUNGUS_MASTER,
    &GOBLIN_WARLORD,
    &GREAT_DRUID,
    &GUARDIAN_OF_THE_TUSK,
    &HIGH_PRIEST,
    &KISKA_RA,
    &KZZY_N_THE_DRAGON_LORD,
    &LORD_OF_FATE,
    &MANDURANG,
    &MERFOLK_SHAMAN,
    &MIND_STEALER,
    &NECROMANCER,
    &NETHER_FIEND,
    &PALADIN,
    &PRIESTESS,
    &PRISMAT,
    &QUELTOSH,
    &SAINTED_ONE,
    &SALTREM_TOR,
    &SEA_DRAKE,
    &SEDGE_BEAST,
    &SEER,
    &SHAPESHIFTER,
    &SORCERER,
    &SORCERESS,
    &SUMMONER,
    &THOUGHT_INVOKER,
    &TROLL_SHAMAN,
    &UNDEAD_KNIGHT,
    &VAMPIRE_LORD,
    &WAR_MAGE,
    &WARLOCK,
    &WHIM,
    &WINGED_STALLION,
    &WITCH,
];

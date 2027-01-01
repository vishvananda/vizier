use vizier_content_text::cardinal::{DecimalSyntax, ENGLISH_CARDINALS as CARDINAL_WORDS};
use vizier_rules::MAXIMUM_BOUNDED_ITEMS;

use crate::{CardCastingRestriction, ManaColor, ManaKind, ManaKindSet, ManaSymbol, PermanentType};

/// Printed limit on a spell's announced X.
#[must_use]
pub const fn variable_maximum_text(maximum: crate::VariableMaximum) -> &'static str {
    match maximum {
        crate::VariableMaximum::ControlledSnowLands => {
            "X can't be greater than the number of snow lands you control."
        }
        crate::VariableMaximum::GreatestControlledToughness => {
            "X can't be greater than the greatest toughness among creatures you control."
        }
        crate::VariableMaximum::PlayersInGame => {
            "X can't be greater than the number of players in the game."
        }
    }
}

/// Printed definition for the chosen-X opponent-graveyard count trait.
pub const OPPONENT_GRAVEYARD_X_DEFINITION: &str = "X is the number of artifact and/or creature cards in an opponent's graveyard as you cast this spell.";

pub const ATTACHED_REANIMATION_ENTRY_TEXT: &str = "When this Aura enters, if it's on the battlefield, it loses \"enchant creature card in a graveyard\" and gains \"enchant creature put onto the battlefield with this Aura.\" Return enchanted creature card to the battlefield under your control and attach this Aura to it.";
pub const ATTACHED_REANIMATION_ENTRY_TAPPED_TEXT: &str = "When this Aura enters, if it's on the battlefield, it loses \"enchant creature card in a graveyard\" and gains \"enchant creature put onto the battlefield with this Aura.\" Put enchanted creature card onto the battlefield tapped under your control and attach this Aura to it.";
pub const ATTACHED_REANIMATION_LEAVE_TEXT: &str =
    "When this Aura leaves the battlefield, that creature's controller sacrifices it.";
pub(super) const BANDING_REMINDER: &str = "Any creatures with banding, and up to one without, can attack in a band. Bands are blocked as a group. If any creatures with banding you control are blocking or being blocked by a creature, you divide that creature's combat damage, not its controller, among any of the creatures it's being blocked by or is blocking.";

pub(super) const PHASING_REMINDER: &str = "This phases in or out before its controller untaps during each of their untap steps. While it's phased out, it's treated as though it doesn't exist.";

vizier_content_text::define_vocabulary! {
    const COLOR_WORDS: ManaColor {
        ManaColor::White => "white",
        ManaColor::Blue => "blue",
        ManaColor::Black => "black",
        ManaColor::Red => "red",
        ManaColor::Green => "green",
        ManaColor::Colorless => "colorless",
    }
    pub const fn color_name;
    pub fn parse_color_name;
}

vizier_content_text::define_vocabulary! {
    const MANA_KIND_WORDS: ManaKind {
        ManaKind::White => "white",
        ManaKind::Blue => "blue",
        ManaKind::Black => "black",
        ManaKind::Red => "red",
        ManaKind::Green => "green",
        ManaKind::Colorless => "colorless",
    }
    pub const fn mana_kind_name;
    pub fn parse_mana_kind_name;
}

#[must_use]
pub fn mana_kind_set_name(set: ManaKindSet) -> Option<String> {
    let names = set
        .kinds()
        .into_iter()
        .map(mana_kind_name)
        .collect::<Vec<_>>();
    match names.as_slice() {
        [] => None,
        [name] => Some((*name).to_owned()),
        _ => Some(format!(
            "{} and/or {}",
            names[..names.len() - 1].join(", "),
            names[names.len() - 1]
        )),
    }
}

/// Formats one typed mana symbol using the source grammar's brace syntax.
#[must_use]
pub fn mana_symbol_text(symbol: &ManaSymbol) -> String {
    match symbol {
        ManaSymbol::Generic(value) => format!("{{{value}}}"),
        ManaSymbol::Kind(kind) => format!("{{{}}}", mana_letter(*kind)),
        ManaSymbol::Variable => "{X}".to_owned(),
        ManaSymbol::Snow => "{S}".to_owned(),
        ManaSymbol::Hybrid(left, right) => {
            format!("{{{}/{}}}", mana_letter(*left), mana_letter(*right))
        }
        ManaSymbol::Phyrexian(kind) => format!("{{{}/P}}", mana_letter(*kind)),
        ManaSymbol::GenericHybrid(value, kind) => {
            format!("{{{value}/{}}}", mana_letter(*kind))
        }
        ManaSymbol::PhyrexianHybrid(left, right) => {
            format!("{{{}/{}/P}}", mana_letter(*left), mana_letter(*right))
        }
    }
}

#[must_use]
const fn mana_letter(kind: ManaKind) -> &'static str {
    match kind {
        ManaKind::White => "W",
        ManaKind::Blue => "U",
        ManaKind::Black => "B",
        ManaKind::Red => "R",
        ManaKind::Green => "G",
        ManaKind::Colorless => "C",
    }
}

/// Parses the bounded cardinal forms accepted by Oracle source clauses.
#[must_use]
pub fn parse_cardinal(value: &str) -> Option<u32> {
    let parsed = parse_nonnegative_cardinal(value)?;
    (1..=u32::from(MAXIMUM_BOUNDED_ITEMS))
        .contains(&parsed)
        .then_some(parsed)
}

/// Parses a nonnegative source count without imposing a choice-enumeration bound.
#[must_use]
pub fn parse_nonnegative_cardinal(value: &str) -> Option<u32> {
    match value {
        "a" => Some(1),
        "twice" => Some(2),
        _ => CARDINAL_WORDS.parse(value, DecimalSyntax::LeadingPlusAndZeros),
    }
}

pub(super) fn cardinal_word(value: i64) -> Option<&'static str> {
    CARDINAL_WORDS.word(u32::try_from(value).ok()?)
}

/// Returns the one canonical sentence for a typed spell timing restriction.
#[must_use]
pub const fn casting_restriction_text(restriction: CardCastingRestriction) -> &'static str {
    match restriction {
        CardCastingRestriction::DeclareBlockersStep => {
            "Cast this spell only during the declare blockers step."
        }
        CardCastingRestriction::CombatBeforeBlockers => {
            "Cast this spell only during combat before blockers are declared."
        }
        CardCastingRestriction::BeforeCombatDamage => {
            "Cast this spell only before the combat damage step."
        }
        CardCastingRestriction::NoPermanentNamedOnBattlefield => {
            "Cast this spell only if no permanents named this card are on the battlefield."
        }
        CardCastingRestriction::FlashIfTargetsControlledPermanent => {
            "You may cast this spell as though it had flash if it targets a permanent you control."
        }
        CardCastingRestriction::NoUntappedPermanentTargets => {
            "You can't choose an untapped permanent as this spell's target as you cast it."
        }
        CardCastingRestriction::NoUntappedCreatureTargets => {
            "You can't choose an untapped creature as this spell's target as you cast it."
        }
    }
}

/// Parses a spell timing sentence using the formatter's canonical vocabulary.
#[must_use]
pub fn parse_casting_restriction(value: &str) -> Option<CardCastingRestriction> {
    [
        CardCastingRestriction::DeclareBlockersStep,
        CardCastingRestriction::CombatBeforeBlockers,
        CardCastingRestriction::BeforeCombatDamage,
        CardCastingRestriction::FlashIfTargetsControlledPermanent,
        CardCastingRestriction::NoUntappedPermanentTargets,
        CardCastingRestriction::NoUntappedCreatureTargets,
    ]
    .into_iter()
    .find(|restriction| casting_restriction_text(*restriction) == value)
}

/// Every subtype a characteristic change can name. The tag of a subtype is
/// one more than its index here, and program hashes depend on it. The order
/// is: the first 34 tags in the order they were added; the other creature
/// types in the order of `creature_subtypes.txt` when this table was made;
/// artifact types; Aura; nonbasic land types. A later subtype is appended at
/// the end of the table, whatever its domain or spelling.
const CHARACTERISTIC_SUBTYPES: &[&str] = &[
    // Tags 1 to 34.
    "Golem",
    "Assembly-Worker",
    "Frog",
    "Fish",
    "Coward",
    "Insect",
    "Wall",
    "Citizen",
    "Treefolk",
    "Clue",
    "Monk",
    "Plant",
    "Boar",
    "Human",
    "Detective",
    "Spirit",
    "Dragon",
    "Treasure",
    "Giant",
    "Zombie",
    "Assassin",
    "Mountain",
    "Forest",
    "Plains",
    "Island",
    "Swamp",
    "Elemental",
    "Demon",
    "Angel",
    "Ooze",
    "Beast",
    "Flagbearer",
    "Symbiote",
    "Elk",
    // The other creature types.
    "Advisor",
    "Aetherborn",
    "Alien",
    "Ally",
    "Antelope",
    "Ape",
    "Archer",
    "Archon",
    "Armadillo",
    "Army",
    "Artificer",
    "Astartes",
    "Atog",
    "Aurochs",
    "Avatar",
    "Azra",
    "Badger",
    "Balloon",
    "Barbarian",
    "Bard",
    "Basilisk",
    "Bat",
    "Bear",
    "Beaver",
    "Beeble",
    "Beholder",
    "Berserker",
    "Bird",
    "Bison",
    "Blinkmoth",
    "Bringer",
    "Brushwagg",
    "Camarid",
    "Camel",
    "Capybara",
    "Caribou",
    "Carrier",
    "Cat",
    "Centaur",
    "Child",
    "Chimera",
    "Cleric",
    "Clown",
    "Cockatrice",
    "Construct",
    "Coyote",
    "Crab",
    "Crocodile",
    "Custodes",
    "Cyberman",
    "Cyclops",
    "C'tan",
    "Dalek",
    "Dauthi",
    "Demigod",
    "Deserter",
    "Devil",
    "Dinosaur",
    "Djinn",
    "Doctor",
    "Dog",
    "Drake",
    "Dreadnought",
    "Drix",
    "Drone",
    "Druid",
    "Dryad",
    "Dwarf",
    "Echidna",
    "Efreet",
    "Egg",
    "Elder",
    "Eldrazi",
    "Elephant",
    "Elf",
    "Employee",
    "Eternal",
    "Eye",
    "Faerie",
    "Ferret",
    "Fox",
    "Fractal",
    "Fungus",
    "Gamer",
    "Gamma",
    "Gargoyle",
    "Germ",
    "Giraffe",
    "Gith",
    "Glimmer",
    "Gnoll",
    "Gnome",
    "Goat",
    "Goblin",
    "God",
    "Gorgon",
    "Graveborn",
    "Gremlin",
    "Griffin",
    "Guest",
    "Hag",
    "Halfling",
    "Hamster",
    "Harpy",
    "Hedgehog",
    "Hellion",
    "Hero",
    "Hippo",
    "Hippogriff",
    "Homarid",
    "Homunculus",
    "Horror",
    "Horse",
    "Hydra",
    "Hyena",
    "Illusion",
    "Imp",
    "Incarnation",
    "Inhuman",
    "Inkling",
    "Inquisitor",
    "Jackal",
    "Jellyfish",
    "Juggernaut",
    "Kangaroo",
    "Kavu",
    "Kirin",
    "Kithkin",
    "Knight",
    "Kobold",
    "Kor",
    "Kraken",
    "Kree",
    "Lamia",
    "Lammasu",
    "Leech",
    "Lemur",
    "Leviathan",
    "Lhurgoyf",
    "Licid",
    "Lizard",
    "Llama",
    "Lobster",
    "Manticore",
    "Masticore",
    "Mercenary",
    "Merfolk",
    "Metathran",
    "Minion",
    "Minotaur",
    "Mite",
    "Mole",
    "Monger",
    "Mongoose",
    "Monkey",
    "Moogle",
    "Moonfolk",
    "Mount",
    "Mouse",
    "Mutant",
    "Myr",
    "Mystic",
    "Nautilus",
    "Necron",
    "Nephilim",
    "Nightmare",
    "Nightstalker",
    "Ninja",
    "Noble",
    "Noggle",
    "Nomad",
    "Nymph",
    "Octopus",
    "Ogre",
    "Orb",
    "Orc",
    "Orgg",
    "Otter",
    "Ouphe",
    "Ox",
    "Oyster",
    "Pangolin",
    "Peasant",
    "Pegasus",
    "Pentavite",
    "Performer",
    "Pest",
    "Phelddagrif",
    "Phoenix",
    "Phyrexian",
    "Pilot",
    "Pincher",
    "Pirate",
    "Platypus",
    "Porcupine",
    "Possum",
    "Praetor",
    "Primarch",
    "Prism",
    "Processor",
    "Qu",
    "Rabbit",
    "Raccoon",
    "Ranger",
    "Rat",
    "Rebel",
    "Reflection",
    "Rhino",
    "Rigger",
    "Robot",
    "Rogue",
    "Sable",
    "Salamander",
    "Samurai",
    "Sand",
    "Saproling",
    "Satyr",
    "Scarecrow",
    "Scientist",
    "Scion",
    "Scorpion",
    "Scout",
    "Sculpture",
    "Seal",
    "Serf",
    "Serpent",
    "Servo",
    "Shade",
    "Shaman",
    "Shapeshifter",
    "Shark",
    "Sheep",
    "Shi'ar",
    "Siren",
    "Skeleton",
    "Skrull",
    "Skunk",
    "Slith",
    "Sliver",
    "Sloth",
    "Slug",
    "Snail",
    "Snake",
    "Soldier",
    "Soltari",
    "Sorcerer",
    "Spawn",
    "Specter",
    "Spellshaper",
    "Sphinx",
    "Spider",
    "Spike",
    "Splinter",
    "Sponge",
    "Spy",
    "Squid",
    "Squirrel",
    "Starfish",
    "Surrakar",
    "Survivor",
    "Synth",
    "Tentacle",
    "Tetravite",
    "Thalakos",
    "Thopter",
    "Thrull",
    "Tiefling",
    "Time Lord",
    "Toy",
    "Trilobite",
    "Triskelavite",
    "Troll",
    "Turtle",
    "Tyranid",
    "Unicorn",
    "Utrom",
    "Vampire",
    "Varmint",
    "Vedalken",
    "Villain",
    "Volver",
    "Walrus",
    "Warlock",
    "Warrior",
    "Weasel",
    "Weird",
    "Werewolf",
    "Whale",
    "Wizard",
    "Wolf",
    "Wolverine",
    "Wombat",
    "Worm",
    "Wraith",
    "Wurm",
    "Yeti",
    "Zubera",
    // Artifact types.
    "Attraction",
    "Blood",
    "Bobblehead",
    "Book",
    "Equipment",
    "Food",
    "Fortification",
    "Gold",
    "Heartwood",
    "Incubator",
    "Infinity",
    "Junk",
    "Lander",
    "Map",
    "Mutagen",
    "Powerstone",
    "Spacecraft",
    "Stone",
    "Vehicle",
    "Vibranium",
    // Enchantment types.
    "Aura",
    // Nonbasic land types.
    "Cave",
    "Desert",
    "Gate",
    "Lair",
    "Locus",
    "Mine",
    "Planet",
    "Power-Plant",
    "Sphere",
    "Tower",
    "Town",
    "Urza's",
    // Creature types of the 2026-11-13 rules, and their artifact type.
    "Aenar",
    "Andorian",
    "Android",
    "Bajoran",
    "Betazoid",
    "Bolian",
    "Borg",
    "Brikar",
    "Caitian",
    "Cardassian",
    "Denobulan",
    "Edosian",
    "El-Aurian",
    "Excalbian",
    "Ferengi",
    "Gorn",
    "Hirogen",
    "Illyrian",
    "Jem'Hadar",
    "Kelpien",
    "Klingon",
    "Kwejian",
    "Lanthanite",
    "Medusan",
    "Melkotian",
    "Na'kuhl",
    "Ocampa",
    "Officer",
    "Orion",
    "Q",
    "Romulan",
    "Talaxian",
    "Talosian",
    "Tamarian",
    "Tellarite",
    "Tholian",
    "Tosk",
    "Tribble",
    "Trill",
    "Vau-N'Akat",
    "Vorta",
    "Vulcan",
    "Xindi",
    "Communicator",
];

/// The artifact types a permanent can gain or lose (CR 205.3g).
const ARTIFACT_SUBTYPES: &[&str] = &[
    "Attraction",
    "Blood",
    "Bobblehead",
    "Book",
    "Clue",
    "Communicator",
    "Equipment",
    "Food",
    "Fortification",
    "Gold",
    "Heartwood",
    "Incubator",
    "Infinity",
    "Junk",
    "Lander",
    "Map",
    "Mutagen",
    "Powerstone",
    "Spacecraft",
    "Stone",
    "Treasure",
    "Vehicle",
    "Vibranium",
];

/// The card type a permanent needs to gain an artifact or land type (CR
/// 205.3d). Creature types and other subtypes return `None`.
#[must_use]
pub fn noncreature_subtype_card_type(value: &str) -> Option<PermanentType> {
    if ARTIFACT_SUBTYPES.contains(&value) {
        Some(PermanentType::Artifact)
    } else {
        crate::is_land_subtype(value).then_some(PermanentType::Land)
    }
}

#[must_use]
pub fn characteristic_subtype_tag(value: &str) -> Option<i64> {
    let index = CHARACTERISTIC_SUBTYPES
        .iter()
        .position(|name| *name == value)?;
    i64::try_from(index + 1).ok()
}

#[must_use]
pub fn characteristic_subtype_name(tag: i64) -> Option<&'static str> {
    let index = usize::try_from(tag.checked_sub(1)?).ok()?;
    CHARACTERISTIC_SUBTYPES.get(index).copied()
}

#[cfg(test)]
#[path = "vocabulary_elemental_tests.rs"]
mod elemental_tests;

#[cfg(test)]
pub(crate) fn assert_elemental_subtype_contract() {
    elemental_tests::assert_elemental_uses_the_next_characteristic_subtype_tag();
}
#[cfg(test)]
#[path = "characteristic_subtype_vocabulary_tests.rs"]
pub(crate) mod characteristic_subtype_vocabulary_tests;

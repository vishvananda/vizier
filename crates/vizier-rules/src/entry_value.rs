//! Public value domains for ordered choices made as an object enters.

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum EntryValueKind {
    Opponent,
    Color,
    BasicLandType,
    CreatureType,
    CardType,
    ColorExceptWhite,
    ColorExceptBlue,
    ColorExceptBlack,
    ColorExceptRed,
    ColorExceptGreen,
    /// One of the two anchor words that the permanent's text prints (rules
    /// 607.2d and 614.12b). The chosen word is stored, not its position, so
    /// a copy with other words reads no choice of its own.
    AnchorWords {
        first: AnchorWord,
        second: AnchorWord,
    },
    /// One of the types or colors that the printed choice lists (rule
    /// 607.2d). The stored value has the quality of the list.
    Listed(ListedTypes),
    /// Any player, the chooser included.
    Player,
    /// The name of a card that the restriction admits (CR 201.3). The domain
    /// is every card name, so an answer is checked and never listed.
    CardName(NameRestriction),
    /// The opponent under whose control the permanent enters (rule 614.12a).
    /// The player who would control it chooses as it enters.
    ControllingOpponent,
    /// "Odd or even" (rule 107.2): the quality of a mana value. Zero is
    /// even.
    Parity,
    /// "Another creature you control": an object, which abilities linked to
    /// this choice name as the chosen creature (rule 607.2d).
    OtherCreature,
    /// An opponent whose hand the player then looks at, before the choice
    /// that follows (rules 614.12a and 701.20e). No value is stored.
    LookedAtOpponent,
}

/// The words of a printed choice among types or colors.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum ListedTypes {
    /// Eight creature types.
    Tribes,
    /// The card types of spells, creatures among them.
    SpellCardTypes,
    /// The card types of spells, planeswalkers in place of creatures.
    NoncreatureSpellCardTypes,
    /// Two basic land types.
    IslandOrSwamp,
    /// Two colors.
    BlackOrRed,
    /// Each card type but creature.
    NoncreatureCardTypes,
}

impl ListedTypes {
    pub const ALL: [Self; 6] = [
        Self::Tribes,
        Self::SpellCardTypes,
        Self::NoncreatureSpellCardTypes,
        Self::IslandOrSwamp,
        Self::BlackOrRed,
        Self::NoncreatureCardTypes,
    ];

    #[must_use]
    pub const fn words(self) -> &'static [&'static str] {
        match self {
            Self::Tribes => &[
                "Elemental",
                "Elf",
                "Faerie",
                "Giant",
                "Goblin",
                "Kithkin",
                "Merfolk",
                "Treefolk",
            ],
            Self::SpellCardTypes => &["Artifact", "Creature", "Enchantment", "Instant", "Sorcery"],
            Self::NoncreatureSpellCardTypes => &[
                "Artifact",
                "Enchantment",
                "Instant",
                "Sorcery",
                "Planeswalker",
            ],
            Self::IslandOrSwamp => &["Island", "Swamp"],
            Self::BlackOrRed => &["Black", "Red"],
            Self::NoncreatureCardTypes => &[
                "Artifact",
                "Battle",
                "Conspiracy",
                "Dungeon",
                "Enchantment",
                "Instant",
                "Kindred",
                "Land",
                "Phenomenon",
                "Plane",
                "Planeswalker",
                "Scheme",
                "Sorcery",
                "Vanguard",
            ],
        }
    }

    /// The kind of value that one word of the list is.
    #[must_use]
    pub const fn quality(self) -> EntryValueKind {
        match self {
            Self::Tribes => EntryValueKind::CreatureType,
            Self::SpellCardTypes | Self::NoncreatureSpellCardTypes | Self::NoncreatureCardTypes => {
                EntryValueKind::CardType
            }
            Self::IslandOrSwamp => EntryValueKind::BasicLandType,
            Self::BlackOrRed => EntryValueKind::Color,
        }
    }
}

/// The cards whose names a printed name choice admits.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum NameRestriction {
    Any,
    Nonland,
    Creature,
    Land,
    NoncreatureNonland,
    NonartifactNonland,
    /// Any name but that of a basic land card.
    NotBasicLand,
    NonbasicLand,
}

impl NameRestriction {
    pub const ALL: [Self; 8] = [
        Self::Any,
        Self::Nonland,
        Self::Creature,
        Self::Land,
        Self::NoncreatureNonland,
        Self::NonartifactNonland,
        Self::NotBasicLand,
        Self::NonbasicLand,
    ];

    /// The words of the printed choice.
    #[must_use]
    pub const fn printed(self) -> &'static str {
        match self {
            Self::Any => "a card name",
            Self::Nonland => "a nonland card name",
            Self::Creature => "a creature card name",
            Self::Land => "a land card name",
            Self::NoncreatureNonland => "a noncreature, nonland card name",
            Self::NonartifactNonland => "a nonartifact, nonland card name",
            Self::NotBasicLand => "a card name other than a basic land card name",
            Self::NonbasicLand => "a nonbasic land card name",
        }
    }

    /// The position in [`Self::ALL`].
    #[must_use]
    pub const fn index(self) -> u8 {
        match self {
            Self::Any => 0,
            Self::Nonland => 1,
            Self::Creature => 2,
            Self::Land => 3,
            Self::NoncreatureNonland => 4,
            Self::NonartifactNonland => 5,
            Self::NotBasicLand => 6,
            Self::NonbasicLand => 7,
        }
    }
}

/// The first entry-value tag of a listed type choice. The list follows.
const LIST_TAG: u8 = 12;

/// The entry-value tags of further listed choices, above the card names.
const SECOND_LIST_TAG: u8 = 249;

/// The entry-value tag of the opponent whose hand is looked at.
const LOOKED_TAG: u8 = 250;

/// The entry-value tag of the choice among the card types but creature.
const NONCREATURE_TYPES_TAG: u8 = 251;

/// The first entry-value tag of a card name choice. The restriction follows.
const NAME_TAG: u8 = 241;

/// The anchor words that a printed entry choice offers.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum AnchorWord {
    Abzan,
    Believe,
    Brotherhood,
    Doubt,
    Dragons,
    Enclave,
    Jeskai,
    Khans,
    Legion,
    Mardu,
    Mirran,
    Ncr,
    Phyrexian,
    Sultai,
    Temur,
}

impl AnchorWord {
    pub const ALL: [Self; 15] = [
        Self::Abzan,
        Self::Believe,
        Self::Brotherhood,
        Self::Doubt,
        Self::Dragons,
        Self::Enclave,
        Self::Jeskai,
        Self::Khans,
        Self::Legion,
        Self::Mardu,
        Self::Mirran,
        Self::Ncr,
        Self::Phyrexian,
        Self::Sultai,
        Self::Temur,
    ];

    #[must_use]
    pub const fn printed(self) -> &'static str {
        match self {
            Self::Abzan => "Abzan",
            Self::Believe => "Believe",
            Self::Brotherhood => "Brotherhood",
            Self::Doubt => "Doubt",
            Self::Dragons => "Dragons",
            Self::Enclave => "Enclave",
            Self::Jeskai => "Jeskai",
            Self::Khans => "Khans",
            Self::Legion => "Legion",
            Self::Mardu => "Mardu",
            Self::Mirran => "Mirran",
            Self::Ncr => "NCR",
            Self::Phyrexian => "Phyrexian",
            Self::Sultai => "Sultai",
            Self::Temur => "Temur",
        }
    }

    #[must_use]
    pub fn from_printed(word: &str) -> Option<Self> {
        Self::ALL
            .into_iter()
            .find(|anchor| anchor.printed() == word)
    }

    /// The position in [`Self::ALL`], from one.
    #[must_use]
    pub const fn tag(self) -> u8 {
        match self {
            Self::Abzan => 1,
            Self::Believe => 2,
            Self::Brotherhood => 3,
            Self::Doubt => 4,
            Self::Dragons => 5,
            Self::Enclave => 6,
            Self::Jeskai => 7,
            Self::Khans => 8,
            Self::Legion => 9,
            Self::Mardu => 10,
            Self::Mirran => 11,
            Self::Ncr => 12,
            Self::Phyrexian => 13,
            Self::Sultai => 14,
            Self::Temur => 15,
        }
    }
}

/// The first entry-value tag of an anchor-word pair. The pair follows as two
/// digits of base [`AnchorWord::ALL`].
const ANCHOR_TAG: u8 = 16;

impl EntryValueKind {
    /// Index in the WUBRG color order, independent of choice-list position.
    #[must_use]
    pub const fn excluded_color_index(self) -> Option<usize> {
        match self {
            Self::ColorExceptWhite => Some(0),
            Self::ColorExceptBlue => Some(1),
            Self::ColorExceptBlack => Some(2),
            Self::ColorExceptRed => Some(3),
            Self::ColorExceptGreen => Some(4),
            Self::Opponent
            | Self::Color
            | Self::BasicLandType
            | Self::CreatureType
            | Self::CardType
            | Self::AnchorWords { .. }
            | Self::Listed(_)
            | Self::Player
            | Self::CardName(_)
            | Self::ControllingOpponent
            | Self::Parity
            | Self::OtherCreature
            | Self::LookedAtOpponent => None,
        }
    }

    /// Whether an object predicate can compare the chosen value with a
    /// characteristic of a tested object. The colors that exclude one color
    /// record a color, and are read as `Color`.
    #[must_use]
    pub const fn is_object_quality(self) -> bool {
        match self {
            Self::Color
            | Self::BasicLandType
            | Self::CreatureType
            | Self::CardType
            | Self::Listed(_)
            | Self::CardName(_)
            | Self::Parity => true,
            Self::Opponent
            | Self::ColorExceptWhite
            | Self::ColorExceptBlue
            | Self::ColorExceptBlack
            | Self::ColorExceptRed
            | Self::ColorExceptGreen
            | Self::AnchorWords { .. }
            | Self::Player
            | Self::ControllingOpponent
            | Self::OtherCreature
            | Self::LookedAtOpponent => false,
        }
    }

    /// The kind that a reader of the stored value names. A listed choice
    /// stores a value of its list's kind.
    #[must_use]
    pub const fn quality(self) -> Self {
        match self {
            Self::Listed(list) => list.quality(),
            Self::Opponent
            | Self::Color
            | Self::BasicLandType
            | Self::CreatureType
            | Self::CardType
            | Self::ColorExceptWhite
            | Self::ColorExceptBlue
            | Self::ColorExceptBlack
            | Self::ColorExceptRed
            | Self::ColorExceptGreen
            | Self::AnchorWords { .. }
            | Self::Player
            | Self::CardName(_)
            | Self::ControllingOpponent
            | Self::Parity
            | Self::OtherCreature
            | Self::LookedAtOpponent => self,
        }
    }

    #[must_use]
    pub const fn tag(self) -> u8 {
        match self {
            Self::Listed(list) => match list {
                ListedTypes::Tribes => LIST_TAG,
                ListedTypes::SpellCardTypes => LIST_TAG + 1,
                ListedTypes::NoncreatureSpellCardTypes => LIST_TAG + 2,
                ListedTypes::IslandOrSwamp => LIST_TAG + 3,
                ListedTypes::BlackOrRed => SECOND_LIST_TAG,
                ListedTypes::NoncreatureCardTypes => NONCREATURE_TYPES_TAG,
            },
            Self::LookedAtOpponent => LOOKED_TAG,
            Self::Opponent => 1,
            Self::Color => 2,
            Self::BasicLandType => 3,
            Self::CreatureType => 4,
            Self::ColorExceptWhite => 5,
            Self::ColorExceptBlue => 6,
            Self::ColorExceptBlack => 7,
            Self::ColorExceptRed => 8,
            Self::ColorExceptGreen => 9,
            Self::CardType => 10,
            Self::Player => 11,
            Self::AnchorWords { first, second } => {
                ANCHOR_TAG + (first.tag() - 1) * 15 + (second.tag() - 1)
            }
            Self::CardName(restriction) => NAME_TAG + restriction.index(),
            Self::ControllingOpponent => 252,
            Self::Parity => 253,
            Self::OtherCreature => 254,
        }
    }

    #[must_use]
    pub const fn from_tag(tag: u8) -> Option<Self> {
        match tag {
            1 => Some(Self::Opponent),
            2 => Some(Self::Color),
            3 => Some(Self::BasicLandType),
            4 => Some(Self::CreatureType),
            5 => Some(Self::ColorExceptWhite),
            6 => Some(Self::ColorExceptBlue),
            7 => Some(Self::ColorExceptBlack),
            8 => Some(Self::ColorExceptRed),
            9 => Some(Self::ColorExceptGreen),
            10 => Some(Self::CardType),
            11 => Some(Self::Player),
            252 => Some(Self::ControllingOpponent),
            253 => Some(Self::Parity),
            254 => Some(Self::OtherCreature),
            NAME_TAG..=248 => Some(Self::CardName(
                NameRestriction::ALL[(tag - NAME_TAG) as usize],
            )),
            ANCHOR_TAG..=240 => {
                let pair = tag - ANCHOR_TAG;
                if pair >= 15 * 15 {
                    return None;
                }
                Some(Self::AnchorWords {
                    first: AnchorWord::ALL[(pair / 15) as usize],
                    second: AnchorWord::ALL[(pair % 15) as usize],
                })
            }
            LIST_TAG..=15 => Some(Self::Listed(ListedTypes::ALL[(tag - LIST_TAG) as usize])),
            SECOND_LIST_TAG => Some(Self::Listed(ListedTypes::BlackOrRed)),
            LOOKED_TAG => Some(Self::LookedAtOpponent),
            NONCREATURE_TYPES_TAG => Some(Self::Listed(ListedTypes::NoncreatureCardTypes)),
            0 | 255.. => None,
        }
    }
}

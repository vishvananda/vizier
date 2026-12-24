//! Deck construction rules of commanders (CR 702.124, 903). They do nothing
//! during a game.

/// A character that a second commander can be, whatever its printing.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum CommanderCharacter {
    Chandra,
    Huatli,
    Nissa,
    Ral,
    Saheeli,
    Tomik,
}

impl CommanderCharacter {
    pub const ALL: [Self; 6] = [
        Self::Chandra,
        Self::Huatli,
        Self::Nissa,
        Self::Ral,
        Self::Saheeli,
        Self::Tomik,
    ];

    #[must_use]
    pub const fn name(self) -> &'static str {
        match self {
            Self::Chandra => "Chandra",
            Self::Huatli => "Huatli",
            Self::Nissa => "Nissa",
            Self::Ral => "Ral",
            Self::Saheeli => "Saheeli",
            Self::Tomik => "Tomik",
        }
    }
}

/// "If this card is your commander, a [character] card can also be your
/// commander."
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct CommanderPairing {
    /// The same text also says that this card can be your commander.
    pub eligible: bool,
    pub character: CommanderCharacter,
}

impl CommanderPairing {
    /// The stable hash and artifact operand.
    #[must_use]
    pub const fn code(self) -> u8 {
        (self.character as u8) * 2 + self.eligible as u8
    }

    #[must_use]
    pub fn from_code(code: u8) -> Option<Self> {
        Some(Self {
            eligible: code % 2 == 1,
            character: *CommanderCharacter::ALL.get(usize::from(code / 2))?,
        })
    }
}

/// The cards that a commander lets its deck hold.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum CommanderCardGroup {
    Lands,
    Auras,
    Angels,
    Phyrexians,
    ArtifactCreaturesAndEquipment,
    InstantsAndSorceries,
    CreaturesWithManaValueSevenOrGreater,
    TransCharacters,
}

impl CommanderCardGroup {
    pub const ALL: [Self; 8] = [
        Self::Lands,
        Self::Auras,
        Self::Angels,
        Self::Phyrexians,
        Self::ArtifactCreaturesAndEquipment,
        Self::InstantsAndSorceries,
        Self::CreaturesWithManaValueSevenOrGreater,
        Self::TransCharacters,
    ];

    /// The printed words for the group.
    #[must_use]
    pub const fn words(self) -> &'static str {
        match self {
            Self::Lands => "land cards",
            Self::Auras => "Aura cards",
            Self::Angels => "Angel cards",
            Self::Phyrexians => "Phyrexian cards",
            Self::ArtifactCreaturesAndEquipment => "artifact creature and Equipment cards",
            Self::InstantsAndSorceries => "instant and sorcery cards",
            Self::CreaturesWithManaValueSevenOrGreater => {
                "creature cards with mana value 7 or greater"
            }
            Self::TransCharacters => "trans characters",
        }
    }
}

/// A permission of a deck whose commander is this card (rule 903.5).
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum CommanderAllowance {
    AnyBasicLands,
    NoMaximumDeckSize,
    /// The group's cards of any color identity.
    AnyColorIdentity(CommanderCardGroup),
    /// The group's cards with one color outside the commander's identity.
    OneAdditionalColor(CommanderCardGroup),
}

impl CommanderAllowance {
    /// The stable hash and artifact operand.
    #[must_use]
    pub const fn code(self) -> u8 {
        match self {
            Self::AnyBasicLands => 0,
            Self::NoMaximumDeckSize => 1,
            Self::AnyColorIdentity(group) => 2 + group as u8 * 2,
            Self::OneAdditionalColor(group) => 3 + group as u8 * 2,
        }
    }

    #[must_use]
    pub fn from_code(code: u8) -> Option<Self> {
        match code {
            0 => Some(Self::AnyBasicLands),
            1 => Some(Self::NoMaximumDeckSize),
            code => {
                let group = *CommanderCardGroup::ALL.get(usize::from((code - 2) / 2))?;
                Some(if code % 2 == 0 {
                    Self::AnyColorIdentity(group)
                } else {
                    Self::OneAdditionalColor(group)
                })
            }
        }
    }

    /// The printed sentence, or clause of a sentence, of the permission.
    #[must_use]
    pub fn sentence(self) -> String {
        match self {
            Self::AnyBasicLands => {
                "A deck with this commander can have any basic land cards.".to_owned()
            }
            Self::NoMaximumDeckSize => {
                "A deck with this commander has no maximum deck size.".to_owned()
            }
            Self::AnyColorIdentity(CommanderCardGroup::Lands) => {
                "A deck with this commander can have any land cards.".to_owned()
            }
            Self::AnyColorIdentity(group) => format!(
                "A deck with this commander can have {} of any color identity.",
                group.words()
            ),
            Self::OneAdditionalColor(group) => format!(
                "A deck with this commander can give {} one color outside its color identity.",
                group.words()
            ),
        }
    }
}

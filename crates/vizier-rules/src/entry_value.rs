//! Public value domains for ordered choices made as an object enters.

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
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
}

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
            | Self::CardType => None,
        }
    }

    #[must_use]
    pub const fn tag(self) -> u8 {
        match self {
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

            _ => None,
        }
    }
}

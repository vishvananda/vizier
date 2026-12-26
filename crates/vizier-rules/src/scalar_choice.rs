//! Finite scalar domains for choices returned to a verified program.
use crate::{DecisionKind, ValueType};

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum ScalarChoiceKind {
    VoteOption,
    CardName,
    Color,
    Boolean,
    BasicLandType,
    LandType,
    CreatureType,
    CounterKind,
    /// One of this many instructions, named by its place in the printed
    /// order (rule 608.2d).
    Branch(u8),
    /// One of some colors, as in "add {R} or {G}" (rule 106.6a). Bit `i` of
    /// the mask admits the color at place `i` of the WUBRG order.
    ColorSubset(u8),
    /// The instructions of a printed list that can be carried out now (rule
    /// 608.2d). Bit `i` of the mask admits the instruction at place `i`. A
    /// choice with no admitted instruction asks nothing.
    BranchSubset(u8),
    /// Any player of the game (rule 608.2d).
    Player,
    /// An opponent of the chooser (rule 102.3).
    Opponent,
    /// A number of energy counters that the chooser can pay (rule 118.3).
    EnergyAmount,
    /// An amount of life that the chooser can pay (rule 119.4).
    LifeAmount,
    /// Any player of the game, drawn at random.
    RandomPlayer,
    /// An opponent of the chooser, drawn at random.
    RandomOpponent,
    /// Any player of the game but the chooser, as in "choose another
    /// player" (rules 102.1 and 608.2d). A teammate is another player.
    OtherPlayer,
    /// A card name that the printed restriction admits (CR 201.3).
    CardNameWithin(crate::NameRestriction),
    /// Any creature type but Wall, as the choice prints.
    CreatureTypeExceptWall,
    /// One of the deck card types selected by the 9-bit mask (rules 205.2a and
    /// 300.1).
    CardTypeSubset(u16),
    /// A contiguous integer range `[min, max]` with `0 <= min <= max <= 62`.
    NumberRange {
        min: u8,
        max: u8,
    },
    /// One of two numbers, as in "choose one result" of two dice (rule
    /// 706.5). Each is at most [`NUMBER_RANGE_MAX`].
    NumberPair {
        first: u8,
        second: u8,
    },
    /// A player from the subset selected by the 16-bit `PlayerId` mask.
    PlayerSubset(u16),
}

/// The fewest and the most instructions that one choice can offer.
pub const BRANCH_OPTIONS: std::ops::RangeInclusive<u8> = 2..=8;
/// The tag of a branch domain is this number plus its count.
const BRANCH_TAG: u8 = 16;
/// The tag of a restricted name domain is this number plus the restriction.
const NAME_WITHIN_TAG: u8 = 192;
const CREATURE_TYPE_EXCEPT_WALL_TAG: u8 = 25;
/// Compact tag for any `CardTypeSubset`; full mask travels in `wire_tag`.
const CARD_TYPE_SUBSET_TAG: u8 = 26;
/// Wire tag prefix carrying the 9-bit `DeckCardType` mask in the low bits.
const CARD_TYPE_SUBSET_WIRE_BASE: u32 = 0x1000;
/// Range of valid 9-bit `DeckCardType` masks (must be nonempty).
pub const CARD_TYPE_SUBSET_MASKS: std::ops::RangeInclusive<u16> = 1..=0b1_1111_1111;
/// Compact tag for any `NumberRange`; bounds travel in `wire_tag`.
const NUMBER_RANGE_TAG: u8 = 27;
/// Wire tag prefix carrying `min` in bits 6..12 and `max` in bits 0..6.
const NUMBER_RANGE_WIRE_BASE: u32 = 0x2000;
/// Largest integer supported by a `NumberRange` scalar choice.
pub const NUMBER_RANGE_MAX: u8 = 62;
/// Compact tag for any `NumberPair`; the numbers travel in `wire_tag`.
const NUMBER_PAIR_TAG: u8 = 29;
/// Wire tag prefix carrying `first` in bits 6..12 and `second` in bits 0..6.
const NUMBER_PAIR_WIRE_BASE: u32 = 0x4000;
/// Compact tag for any `PlayerSubset`; full mask travels in `wire_tag`.
const PLAYER_SUBSET_TAG: u8 = 28;
/// Wire tag prefix carrying the 16-bit `PlayerId` mask in the low bits.
const PLAYER_SUBSET_WIRE_BASE: u32 = 0x1_0000;
/// Number of player index bits carried by `PlayerSubset`.
pub const PLAYER_SUBSET_BITS: u32 = 16;
/// A choice among some colors offers at least one and not all five.
pub const COLOR_SUBSET_MASKS: std::ops::RangeInclusive<u8> = 1..=30;
/// The tag of a color subset is this number plus its mask.
const COLOR_SUBSET_TAG: u8 = 32;
/// The most instructions of a list whose possible ones are offered.
pub const MAXIMUM_POSSIBLE_BRANCHES: u8 = 7;
/// Bit `i` admits the instruction at place `i`, up to the maximum.
pub const BRANCH_SUBSET_MASKS: std::ops::RangeInclusive<u8> = 0..=127;
/// The tag of a branch subset is this number plus its mask.
const BRANCH_SUBSET_TAG: u8 = 64;

impl ScalarChoiceKind {
    /// Whether the game draws the answer, so that no player is asked.
    #[must_use]
    pub const fn by_chance(self) -> bool {
        matches!(self, Self::RandomPlayer | Self::RandomOpponent)
    }
    /// The domain that the decision kind of a choice reads from this set of
    /// options: a random choice of a player draws from the players offered.
    #[must_use]
    pub const fn drawn_as(self, kind: DecisionKind) -> Self {
        match (self, kind) {
            (Self::Player, DecisionKind::PlayerAtRandom) => Self::RandomPlayer,
            (Self::Opponent, DecisionKind::PlayerAtRandom) => Self::RandomOpponent,
            _ => self,
        }
    }
    #[must_use]
    pub const fn tag(self) -> u8 {
        match self {
            Self::VoteOption => 6,
            Self::CardName => 1,
            Self::Color => 2,
            Self::Boolean => 3,
            Self::BasicLandType => 4,
            Self::LandType => 7,
            Self::CounterKind => 8,
            Self::CreatureType => 5,
            Self::Player => 9,
            Self::Opponent => 10,
            Self::EnergyAmount => 11,
            Self::LifeAmount => 12,
            Self::RandomPlayer => 13,
            Self::RandomOpponent => 14,
            Self::OtherPlayer => 15,
            Self::CardNameWithin(restriction) => NAME_WITHIN_TAG + restriction.index(),
            Self::CreatureTypeExceptWall => CREATURE_TYPE_EXCEPT_WALL_TAG,
            Self::CardTypeSubset(_) => CARD_TYPE_SUBSET_TAG,
            Self::NumberRange { .. } => NUMBER_RANGE_TAG,
            Self::PlayerSubset(_) => PLAYER_SUBSET_TAG,
            Self::NumberPair { .. } => NUMBER_PAIR_TAG,
            Self::Branch(count) => BRANCH_TAG + count,
            Self::ColorSubset(mask) => COLOR_SUBSET_TAG + mask,
            Self::BranchSubset(mask) => BRANCH_SUBSET_TAG + mask,
        }
    }
    /// Tag used on the wire, carrying the full mask for `CardTypeSubset`.
    #[must_use]
    pub const fn wire_tag(self) -> u32 {
        match self {
            Self::CardTypeSubset(mask) => CARD_TYPE_SUBSET_WIRE_BASE | mask as u32,
            Self::NumberRange { min, max } => {
                NUMBER_RANGE_WIRE_BASE | ((min as u32) << 6) | max as u32
            }
            Self::PlayerSubset(mask) => PLAYER_SUBSET_WIRE_BASE | mask as u32,
            Self::NumberPair { first, second } => {
                NUMBER_PAIR_WIRE_BASE | ((first as u32) << 6) | second as u32
            }
            Self::VoteOption
            | Self::CardName
            | Self::Color
            | Self::Boolean
            | Self::BasicLandType
            | Self::LandType
            | Self::CreatureType
            | Self::CounterKind
            | Self::Branch(_)
            | Self::ColorSubset(_)
            | Self::BranchSubset(_)
            | Self::Player
            | Self::Opponent
            | Self::EnergyAmount
            | Self::LifeAmount
            | Self::RandomPlayer
            | Self::RandomOpponent
            | Self::OtherPlayer
            | Self::CardNameWithin(_)
            | Self::CreatureTypeExceptWall => self.tag() as u32,
        }
    }
    /// Decode a wire tag produced by [`Self::wire_tag`].
    #[must_use]
    pub const fn from_wire_tag(tag: u32) -> Option<Self> {
        if tag >= CARD_TYPE_SUBSET_WIRE_BASE && tag <= CARD_TYPE_SUBSET_WIRE_BASE | 0b1_1111_1111 {
            let bytes = (tag & 0b1_1111_1111).to_le_bytes();
            let mask = u16::from_le_bytes([bytes[0], bytes[1]]);
            if mask == 0 {
                None
            } else {
                Some(Self::CardTypeSubset(mask))
            }
        } else if tag >= NUMBER_RANGE_WIRE_BASE && tag <= NUMBER_RANGE_WIRE_BASE | 0x0FFF {
            let min = ((tag >> 6) & 0x3F).to_le_bytes()[0];
            let max = (tag & 0x3F).to_le_bytes()[0];
            if min <= max && max <= NUMBER_RANGE_MAX {
                Some(Self::NumberRange { min, max })
            } else {
                None
            }
        } else if tag >= NUMBER_PAIR_WIRE_BASE && tag <= NUMBER_PAIR_WIRE_BASE | 0x0FFF {
            let first = ((tag >> 6) & 0x3F).to_le_bytes()[0];
            let second = (tag & 0x3F).to_le_bytes()[0];
            if first <= NUMBER_RANGE_MAX && second <= NUMBER_RANGE_MAX {
                Some(Self::NumberPair { first, second })
            } else {
                None
            }
        } else if tag >= PLAYER_SUBSET_WIRE_BASE && tag <= PLAYER_SUBSET_WIRE_BASE | 0xFFFF {
            let bytes = (tag & 0xFFFF).to_le_bytes();
            Some(Self::PlayerSubset(u16::from_le_bytes([bytes[0], bytes[1]])))
        } else if tag <= u8::MAX as u32 {
            Self::from_tag(tag.to_le_bytes()[0])
        } else {
            None
        }
    }
    #[must_use]
    pub const fn from_tag(tag: u8) -> Option<Self> {
        match tag {
            6 => Some(Self::VoteOption),
            1 => Some(Self::CardName),
            2 => Some(Self::Color),
            3 => Some(Self::Boolean),
            4 => Some(Self::BasicLandType),
            7 => Some(Self::LandType),
            8 => Some(Self::CounterKind),
            5 => Some(Self::CreatureType),
            9 => Some(Self::Player),
            10 => Some(Self::Opponent),
            11 => Some(Self::EnergyAmount),
            12 => Some(Self::LifeAmount),
            13 => Some(Self::RandomPlayer),
            14 => Some(Self::RandomOpponent),
            15 => Some(Self::OtherPlayer),
            CREATURE_TYPE_EXCEPT_WALL_TAG => Some(Self::CreatureTypeExceptWall),
            // The unrestricted domain keeps its own tag.
            193..=199 => Some(Self::CardNameWithin(
                crate::NameRestriction::ALL[(tag - NAME_WITHIN_TAG) as usize],
            )),
            18..=24 => Some(Self::Branch(tag - BRANCH_TAG)),
            33..=62 => Some(Self::ColorSubset(tag - COLOR_SUBSET_TAG)),
            64..=191 => Some(Self::BranchSubset(tag - BRANCH_SUBSET_TAG)),
            _ => None,
        }
    }
    #[must_use]
    pub const fn value_type(self) -> ValueType {
        match self {
            Self::VoteOption
            | Self::LandType
            | Self::CardTypeSubset(_)
            | Self::NumberRange { .. }
            | Self::NumberPair { .. }
            | Self::Branch(_)
            | Self::BranchSubset(_)
            | Self::EnergyAmount
            | Self::LifeAmount => ValueType::Int,
            Self::CardName | Self::CardNameWithin(_) => ValueType::CardName,
            Self::Color | Self::ColorSubset(_) => ValueType::Color,
            Self::Boolean => ValueType::Bool,
            Self::BasicLandType => ValueType::BasicLandType,
            Self::CreatureType | Self::CreatureTypeExceptWall => ValueType::Subtype,
            Self::CounterKind => ValueType::CounterKind,
            Self::Player
            | Self::Opponent
            | Self::RandomPlayer
            | Self::RandomOpponent
            | Self::OtherPlayer
            | Self::PlayerSubset(_) => ValueType::Player,
        }
    }
    #[must_use]
    pub const fn decision_kind(self) -> DecisionKind {
        match self {
            Self::VoteOption => DecisionKind::NameValue,
            Self::CardName | Self::CardNameWithin(_) => DecisionKind::NameCard,
            Self::Color | Self::ColorSubset(_) => DecisionKind::Color,
            Self::Boolean => DecisionKind::Boolean,
            Self::BasicLandType => DecisionKind::BasicLandType,
            Self::LandType => DecisionKind::LandType,
            Self::CardTypeSubset(_) => DecisionKind::CardType,
            Self::CreatureType | Self::CreatureTypeExceptWall => DecisionKind::CreatureType,
            Self::CounterKind => DecisionKind::CounterKind,
            Self::Branch(_)
            | Self::BranchSubset(_)
            | Self::NumberRange { .. }
            | Self::NumberPair { .. }
            | Self::EnergyAmount
            | Self::LifeAmount => DecisionKind::Branch,
            Self::Player | Self::Opponent | Self::OtherPlayer | Self::PlayerSubset(_) => {
                DecisionKind::Player
            }
            Self::RandomPlayer | Self::RandomOpponent => DecisionKind::PlayerAtRandom,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_random_player_choice_draws_from_the_offered_players() {
        for (offered, drawn) in [
            (ScalarChoiceKind::Player, ScalarChoiceKind::RandomPlayer),
            (ScalarChoiceKind::Opponent, ScalarChoiceKind::RandomOpponent),
        ] {
            assert_eq!(offered.drawn_as(DecisionKind::Player), offered);
            assert_eq!(offered.drawn_as(DecisionKind::PlayerAtRandom), drawn);
            assert_eq!(drawn.decision_kind(), DecisionKind::PlayerAtRandom);
            assert!(drawn.by_chance() && !offered.by_chance());
            assert_eq!(ScalarChoiceKind::from_tag(drawn.tag()), Some(drawn));
        }
    }
}

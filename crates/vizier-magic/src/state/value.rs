use vizier_content_magic::{
    AbilityDefId, BasicLandType, CardDefId, CardNameId, KeywordAbilityId, TextWordDomain,
};
use vizier_core::{CheckedI64, ObjectId, PlayerId};

use super::{CardComponentId, DesignationKindId, LastKnownId, RuleTag};

pub const CLASS_LEVEL_DESIGNATION: DesignationKindId = DesignationKindId(14);
pub const CHOSEN_BASIC_LAND_TYPE_DESIGNATION: DesignationKindId = DesignationKindId(3);
pub const CHOSEN_PLAYER_DESIGNATION: DesignationKindId = DesignationKindId(4);
pub const CHOSEN_INTEGER_DESIGNATION: DesignationKindId = DesignationKindId(5);
pub const LAST_AVAILABLE_INFORMATION_DESIGNATION: DesignationKindId = DesignationKindId(6);
pub const CHOSEN_COLOR_DESIGNATION: DesignationKindId = DesignationKindId(7);
pub const CHOSEN_CREATURE_TYPE_DESIGNATION: DesignationKindId = DesignationKindId(18);
/// Provisional chosen-card-type tag for entry declarations.
pub const CHOSEN_CARD_TYPE_DESIGNATION: DesignationKindId = DesignationKindId(33);
pub const CHOSEN_CARD_NAME_DESIGNATION: DesignationKindId = DesignationKindId(8);
pub const BLOCKED_SINCE_UPKEEP_DESIGNATION: DesignationKindId = DesignationKindId(9);
pub const BLOCKED_THIS_TURN_DESIGNATION: DesignationKindId = DesignationKindId(10);
pub const SUSPECTED_DESIGNATION: DesignationKindId = DesignationKindId(22);
pub const SADDLED_DESIGNATION: DesignationKindId = DesignationKindId(17);
pub const SOLVED_DESIGNATION: DesignationKindId = DesignationKindId(25);
pub const ENDURING_STORY_DESIGNATION: DesignationKindId = DesignationKindId(30);
pub const RIOT_HASTE_DESIGNATION: DesignationKindId = DesignationKindId(26);
pub const RENOWNED_DESIGNATION: DesignationKindId = DesignationKindId(20);
pub const MONARCH_DESIGNATION: DesignationKindId = DesignationKindId(21);
pub const TRANSFORMED_AT_DESIGNATION: DesignationKindId = DesignationKindId(19);
pub const MONSTROUS_DESIGNATION: DesignationKindId = DesignationKindId(15);
pub const EXERTED_DESIGNATION: DesignationKindId = DesignationKindId(14);
pub const PREPARED_DESIGNATION: DesignationKindId = DesignationKindId(12);
pub const PREPARED_SOURCE_DESIGNATION: DesignationKindId = DesignationKindId(13);

pub const CITYS_BLESSING_DESIGNATION: DesignationKindId = DesignationKindId(16);

pub type GameInt = CheckedI64;

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum Color {
    White,
    Blue,
    Black,
    Red,
    Green,
}

impl Color {
    pub const ALL: [Self; 5] = [Self::White, Self::Blue, Self::Black, Self::Red, Self::Green];
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum TextWordSubstitution {
    BasicLandType {
        from: BasicLandType,
        to: BasicLandType,
    },
    Color {
        from: Color,
        to: Color,
    },
}

impl TextWordSubstitution {
    #[must_use]
    pub const fn domain(self) -> TextWordDomain {
        match self {
            Self::BasicLandType { .. } => TextWordDomain::BasicLandType,
            Self::Color { .. } => TextWordDomain::Color,
        }
    }

    #[must_use]
    pub const fn has_distinct_words(self) -> bool {
        match self {
            Self::BasicLandType { from, to } => from as u8 != to as u8,
            Self::Color { from, to } => from as u8 != to as u8,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum ObjectReference {
    Live(ObjectId),
    LastKnown(LastKnownId),
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum TypedValue<O = ObjectReference, C = CardComponentId> {
    Bool(bool),
    Integer(GameInt),
    Player(PlayerId),
    Object(O),
    Component(C),
    AbilityDefinition(AbilityDefId),
    BasicLandType(BasicLandType),
    CardDefinition(CardDefId),
    CardName(CardNameId),
    CreatureType(vizier_content_magic::SubtypeId),
    CardType(vizier_content_magic::CardTypeId),
    Color(Color),
    KeywordAbility(KeywordAbilityId),
    Rule(RuleTag),
}

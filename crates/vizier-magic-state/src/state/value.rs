use vizier_content_magic::{
    AbilityDefId, BasicLandType, CardDefId, CardNameId, KeywordAbilityId, TextWordDomain,
};
use vizier_core::{CheckedI64, ObjectId, PlayerId};

use super::{CardComponentId, DesignationKindId, LastKnownId, RuleTag};

/// Declaration history read by attack eligibility queries (CR 508.1).
pub const COULD_ATTACK: DesignationKindId = DesignationKindId(31);
/// On an attacker: the player it was declared to attack, or whose
/// planeswalker or battle it was declared to attack (rule 508.5).
pub const DECLARED_DEFENDER: DesignationKindId = DesignationKindId(35);
/// On an attacking player: a player they attacked this turn.
pub const ATTACKED_PLAYER: DesignationKindId = DesignationKindId(36);
/// On a defending player: was attacked during this declare attackers step (CR 508.1).
pub const PLAYER_ATTACKED_DESIGNATION: DesignationKindId = DesignationKindId(24);
/// On a defending player: blocker/attacker pairs declared this turn (CR 509.1g-h).
pub const COMBAT_OPPONENTS_DESIGNATION: DesignationKindId = DesignationKindId(34);
/// On a player whose opponent lost life this turn (CR 702.137).
pub const SPECTACLE_ENTITLEMENT_DESIGNATION: DesignationKindId = DesignationKindId(28);
/// On a player who dealt combat damage to a player with a creature type this turn (CR 702.76).
pub const PROWL_ENTITLEMENT_DESIGNATION: DesignationKindId = DesignationKindId(29);

pub const CLASS_LEVEL_DESIGNATION: DesignationKindId = DesignationKindId(14);
pub const CHOSEN_BASIC_LAND_TYPE_DESIGNATION: DesignationKindId = DesignationKindId(3);
/// A permanent that owes its choice as it was turned face up (rule 708.11).
pub const FACE_UP_CHOICE_DESIGNATION: DesignationKindId = DesignationKindId(708_011);
pub const CHOSEN_PLAYER_DESIGNATION: DesignationKindId = DesignationKindId(4);
/// The last public player choice on resolution, independent of entry choices.
pub const LAST_CHOSEN_PLAYER: DesignationKindId = DesignationKindId(70556);
pub const LAST_CHOSEN_PLAYER_RULE: RuleTag = RuleTag(70556);
pub const CHOSEN_INTEGER_DESIGNATION: DesignationKindId = DesignationKindId(5);
pub const LAST_AVAILABLE_INFORMATION_DESIGNATION: DesignationKindId = DesignationKindId(6);
pub const CHOSEN_COLOR_DESIGNATION: DesignationKindId = DesignationKindId(7);
pub const CHOSEN_CREATURE_TYPE_DESIGNATION: DesignationKindId = DesignationKindId(18);
/// Provisional chosen-card-type tag for entry declarations.
pub const CHOSEN_CARD_TYPE_DESIGNATION: DesignationKindId = DesignationKindId(33);
pub const CHOSEN_CARD_NAME_DESIGNATION: DesignationKindId = DesignationKindId(8);
/// The anchor word a permanent's controller chose, as its tag.
pub const CHOSEN_ANCHOR_WORD_DESIGNATION: DesignationKindId = DesignationKindId(60);
/// The object a permanent's controller chose as it entered.
pub const CHOSEN_OBJECT_DESIGNATION: DesignationKindId = DesignationKindId(68);
/// The words "even" and "odd" of a chosen quality are stored as anchor words
/// are, with tags that no anchor word has. Each is this value plus the
/// remainder of a number of that parity.
pub const CHOSEN_EVEN_WORD: i64 = 100;
pub const BLOCKED_SINCE_UPKEEP_DESIGNATION: DesignationKindId = DesignationKindId(9);
pub const BLOCKED_THIS_TURN_DESIGNATION: DesignationKindId = DesignationKindId(10);
pub const SUSPECTED_DESIGNATION: DesignationKindId = DesignationKindId(22);
pub const SADDLED_DESIGNATION: DesignationKindId = DesignationKindId(17);
pub const SOLVED_DESIGNATION: DesignationKindId = DesignationKindId(25);
/// Harnessed belongs to a single battlefield incarnation.
pub const HARNESSED_DESIGNATION: DesignationKindId = DesignationKindId(70_558);
pub const ENDURING_STORY_DESIGNATION: DesignationKindId = DesignationKindId(30);
pub const RIOT_HASTE_DESIGNATION: DesignationKindId = DesignationKindId(26);
/// Haste that spent mana gave the spell this permanent was (CR 106.6a).
pub const MANA_HASTE_DESIGNATION: DesignationKindId = DesignationKindId(42);
/// The times that the spell which became this permanent was kicked.
pub const KICKER_DESIGNATION: DesignationKindId = DesignationKindId(37);
/// The optional costs paid for the spell that this permanent was (CR 400.7d).
pub const CAST_COSTS_DESIGNATION: DesignationKindId = DesignationKindId(63);
/// How the spell that became the permanent was cast (rule 400.7d).
pub const CAST_ORIGIN_DESIGNATION: DesignationKindId = DesignationKindId(903_059);
/// Mana kinds, sources, and convokers spent to cast the spell (rules 400.7d, 601.2h).
pub const CASTING_MANA_DESIGNATION: DesignationKindId = DesignationKindId(400_007);
/// The value of X of the spell that became the permanent (rule 107.3m).
pub const CAST_X_DESIGNATION: DesignationKindId = DesignationKindId(107_013);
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

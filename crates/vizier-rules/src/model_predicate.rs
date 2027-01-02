//! A predicate over one object, evaluated by `SelectMatching`.

use crate::{EntryValueKind, IntegerComparison, ValueType};

/// An integer read from the candidate, its controller or its cast history.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum ObjectNumber {
    Power,
    Toughness,
    ManaValue,
    /// How many of the five colors the object has (rule 105.2).
    ColorCount,
    /// The sum of the current power and toughness of one object.
    PowerPlusToughness,
    /// The power after the effects that set it, and before the counters and
    /// effects that modify it (rule 208.4b).
    BasePower,
    /// The toughness that [`Self::BasePower`] reads for power.
    BaseToughness,
    /// How often the card was cast from the command zone this game, which is
    /// the count of its commander tax (rule 903.8).
    CommandZoneCasts,
    /// The total toxic value of a permanent (rule 702.164b).
    ToxicValue,
    /// Cards in the graveyard of the candidate's current controller.
    ControllerGraveyardCardCount,
    /// The one-based position of a live spell among all casts of this turn
    /// (rule 601.2i). Zero when the object was not cast, as for a spell copy.
    CastPositionThisTurn,
}

impl ObjectNumber {
    /// These counts require live controller and zone state and are supported
    /// only by a literal `ObjectPredicate::Compare`.
    #[must_use]
    pub const fn is_controller_count(self) -> bool {
        match self {
            Self::ControllerGraveyardCardCount => true,
            Self::CastPositionThisTurn
            | Self::Power
            | Self::Toughness
            | Self::ManaValue
            | Self::ColorCount
            | Self::PowerPlusToughness
            | Self::BasePower
            | Self::BaseToughness
            | Self::CommandZoneCasts
            | Self::ToxicValue => false,
        }
    }

    /// These live values cannot be aggregated or read from recorded
    /// characteristics, and require a literal `ObjectPredicate::Compare`.
    #[must_use]
    pub const fn requires_literal_comparison(self) -> bool {
        self.is_controller_count() || matches!(self, Self::CastPositionThisTurn)
    }

    #[must_use]
    pub const fn tag(self) -> u8 {
        match self {
            Self::Power => 1,
            Self::Toughness => 2,
            Self::ManaValue => 3,
            Self::ColorCount => 4,
            Self::PowerPlusToughness => 27,
            Self::BasePower => 107,
            Self::BaseToughness => 108,
            Self::CommandZoneCasts => 109,
            Self::ToxicValue => 110,
            Self::ControllerGraveyardCardCount => 112,
            Self::CastPositionThisTurn => 114,
        }
    }

    #[must_use]
    pub const fn from_tag(tag: u8) -> Option<Self> {
        match tag {
            1 => Some(Self::Power),
            2 => Some(Self::Toughness),
            3 => Some(Self::ManaValue),
            4 => Some(Self::ColorCount),
            27 => Some(Self::PowerPlusToughness),
            107 => Some(Self::BasePower),
            108 => Some(Self::BaseToughness),
            109 => Some(Self::CommandZoneCasts),
            110 => Some(Self::ToxicValue),
            112 => Some(Self::ControllerGraveyardCardCount),
            114 => Some(Self::CastPositionThisTurn),
            _ => None,
        }
    }
}

/// A reduction over the current numeric characteristics of a selection.
/// An empty selection yields zero, even for an extremum (rule 107.2).
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum ObjectReduction {
    Sum,
    Maximum,
    Minimum,
    CountDistinct,
    /// The most objects that have one value of the quality in common.
    LargestGroup,
}

impl ObjectReduction {
    #[must_use]
    pub const fn tag(self) -> u8 {
        match self {
            Self::Sum => 1,
            Self::Maximum => 2,
            Self::Minimum => 3,
            Self::CountDistinct => 4,
            Self::LargestGroup => 5,
        }
    }

    #[must_use]
    pub const fn from_tag(tag: u8) -> Option<Self> {
        match tag {
            1 => Some(Self::Sum),
            2 => Some(Self::Maximum),
            3 => Some(Self::Minimum),
            4 => Some(Self::CountDistinct),
            5 => Some(Self::LargestGroup),
            _ => None,
        }
    }
}

/// A quality of an object that has any number of values, also none
/// (rules 105.2, 122.1, 201.2 and 205).
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum ObjectQuality {
    Name,
    CardType,
    CreatureType,
    Color,
    CounterKind,
    /// All its card types as one value, so that two objects have it in common
    /// only when they have exactly the same card types (rule 205.2).
    CardTypeSet,
    /// All its colors as one value, also no color (rule 105.2c).
    ColorSet,
}

/// What a reduction reads from each selected object. The two kinds share one
/// tag space.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum ObjectMeasure {
    Number(ObjectNumber),
    /// Only a distinct count reads the values of a quality.
    Quality(ObjectQuality),
    /// The counters of one kind, or of every kind. Only a sum reads them.
    Counters(Option<crate::CounterKind>),
}

/// The wire tag of [`ObjectMeasure::Counters`], above the tag of
/// [`SharedQuality::CardTypeAmong`]. The counter kind follows it.
pub const COUNTERS_MEASURE_TAG: u8 = 11;

impl ObjectMeasure {
    /// The byte after [`Self::tag`]: the counter kind, or zero for every kind.
    #[must_use]
    pub const fn operand(self) -> Option<u8> {
        match self {
            Self::Number(_) | Self::Quality(_) => None,
            Self::Counters(None) => Some(0),
            Self::Counters(Some(kind)) => Some(kind.tag()),
        }
    }
    #[must_use]
    pub const fn tag(self) -> u8 {
        match self {
            Self::Number(number) => number.tag(),
            Self::Quality(ObjectQuality::Name) => 5,
            Self::Quality(ObjectQuality::CardType) => 6,
            Self::Quality(ObjectQuality::CreatureType) => 7,
            Self::Quality(ObjectQuality::Color) => 8,
            Self::Quality(ObjectQuality::CounterKind) => 9,
            Self::Counters(_) => COUNTERS_MEASURE_TAG,
            Self::Quality(ObjectQuality::CardTypeSet) => 12,
            Self::Quality(ObjectQuality::ColorSet) => 13,
        }
    }

    #[must_use]
    pub const fn from_tag(tag: u8) -> Option<Self> {
        match tag {
            5 => Some(Self::Quality(ObjectQuality::Name)),
            6 => Some(Self::Quality(ObjectQuality::CardType)),
            7 => Some(Self::Quality(ObjectQuality::CreatureType)),
            8 => Some(Self::Quality(ObjectQuality::Color)),
            9 => Some(Self::Quality(ObjectQuality::CounterKind)),
            12 => Some(Self::Quality(ObjectQuality::CardTypeSet)),
            13 => Some(Self::Quality(ObjectQuality::ColorSet)),
            _ => match ObjectNumber::from_tag(tag) {
                Some(
                    number @ (ObjectNumber::Power
                    | ObjectNumber::Toughness
                    | ObjectNumber::ManaValue
                    | ObjectNumber::ColorCount
                    | ObjectNumber::PowerPlusToughness
                    | ObjectNumber::BasePower
                    | ObjectNumber::BaseToughness
                    | ObjectNumber::CommandZoneCasts
                    | ObjectNumber::ToxicValue),
                ) => Some(Self::Number(number)),
                Some(
                    ObjectNumber::ControllerGraveyardCardCount | ObjectNumber::CastPositionThisTurn,
                )
                | None => None,
            },
        }
    }
}

/// The quality by which a candidate is compared with other objects.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum SharedQuality {
    /// A quality that a distinct count also reads.
    Of(ObjectQuality),
    /// A card type among these, as the runtime bits of the region card types:
    /// "shares a permanent type with".
    CardTypeAmong(u8),
}

/// The wire tag of [`SharedQuality::CardTypeAmong`], above the tags of
/// [`ObjectMeasure`]. The mask follows it.
pub const SHARED_CARD_TYPE_AMONG_TAG: u8 = 10;

/// What a candidate is compared with.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum SharedWith {
    /// The object in the input.
    Object,
    /// At least one object of the set in the input.
    AnyOf,
    /// At least one object of the set in the input that is not the candidate.
    AnotherOf,
    /// A value that the most objects of the set in the input have. Each
    /// value with that count qualifies.
    MostCommonOf,
}

impl SharedWith {
    #[must_use]
    pub const fn tag(self) -> u8 {
        match self {
            Self::Object => 1,
            Self::AnyOf => 2,
            Self::AnotherOf => 3,
            Self::MostCommonOf => 4,
        }
    }

    #[must_use]
    pub const fn from_tag(tag: u8) -> Option<Self> {
        match tag {
            1 => Some(Self::Object),
            2 => Some(Self::AnyOf),
            3 => Some(Self::AnotherOf),
            4 => Some(Self::MostCommonOf),
            _ => None,
        }
    }

    /// The type of the input that holds the other object or objects.
    #[must_use]
    pub const fn input_type(self) -> ValueType {
        match self {
            Self::Object => ValueType::Object,
            Self::AnyOf | Self::AnotherOf | Self::MostCommonOf => ValueType::ObjectSet,
        }
    }
}

/// A keyword that an object has in any form, with any cost or parameter
/// (rule 702).
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum KeywordFamilyFact {
    /// The card prints the cost (rule 702.34).
    Flashback,
    /// The card prints the cost (rule 702.146).
    Disturb,
    /// The card prints the cost (rule 702.173).
    Freerunning,
    /// The card prints a kicker cost (rule 702.33).
    Kicker,
    /// The card prints the cost (rule 702.140).
    Mutate,
    /// The object has a cycling or typecycling ability (rule 702.29).
    Cycling,
    /// The object has a morph or megamorph ability (rule 702.37).
    Morph,
    /// The object has a disguise ability (rule 702.168).
    Disguise,
    /// The object has a toxic ability (rule 702.164).
    Toxic,
    /// The object has a decayed ability (rule 702.147).
    Decayed,
    /// The object has an unearth ability (rule 702.84).
    Unearth,
    /// The object has a modular ability (rule 702.43).
    Modular,
    /// The object has a fading ability (rule 702.32).
    Fading,
    /// The object has an exhaust ability (rule 702.177).
    Exhaust,
    /// The object has an embalm ability (rule 702.128).
    Embalm,
    /// The object has an eternalize ability (rule 702.129).
    Eternalize,
    /// The object has a warp ability (rule 702.185).
    Warp,
    /// The object has a blitz ability (rule 702.152).
    Blitz,
    /// The object has a foretell ability (rule 702.143).
    Foretell,
    /// The card has doctor's companion (rule 702.124).
    DoctorsCompanion,
    /// The spell has convoke, printed or given by a rule (rule 702.51).
    Convoke,
    /// The spell has cascade, printed or given by a rule (rule 702.85).
    Cascade,
    /// The object currently has a level up ability (rule 702.87).
    LevelUp,
}

impl KeywordFamilyFact {
    #[must_use]
    pub const fn tag(self) -> u8 {
        match self {
            Self::Flashback => 1,
            Self::Disturb => 2,
            Self::Freerunning => 3,
            Self::Kicker => 4,
            Self::Mutate => 5,
            Self::Cycling => 6,
            Self::Morph => 7,
            Self::Disguise => 8,
            Self::Toxic => 9,
            Self::Decayed => 10,
            Self::Unearth => 11,
            Self::Modular => 12,
            Self::Fading => 13,
            Self::Exhaust => 14,
            Self::Embalm => 15,
            Self::Eternalize => 16,
            Self::Warp => 17,
            Self::Blitz => 18,
            Self::Foretell => 19,
            Self::DoctorsCompanion => 20,
            Self::Convoke => 21,
            Self::Cascade => 22,
            Self::LevelUp => 23,
        }
    }

    #[must_use]
    pub const fn from_tag(tag: u8) -> Option<Self> {
        match tag {
            1 => Some(Self::Flashback),
            2 => Some(Self::Disturb),
            3 => Some(Self::Freerunning),
            4 => Some(Self::Kicker),
            5 => Some(Self::Mutate),
            6 => Some(Self::Cycling),
            7 => Some(Self::Morph),
            8 => Some(Self::Disguise),
            9 => Some(Self::Toxic),
            10 => Some(Self::Decayed),
            11 => Some(Self::Unearth),
            12 => Some(Self::Modular),
            13 => Some(Self::Fading),
            14 => Some(Self::Exhaust),
            15 => Some(Self::Embalm),
            16 => Some(Self::Eternalize),
            17 => Some(Self::Warp),
            18 => Some(Self::Blitz),
            19 => Some(Self::Foretell),
            20 => Some(Self::DoctorsCompanion),
            21 => Some(Self::Convoke),
            22 => Some(Self::Cascade),
            23 => Some(Self::LevelUp),
            _ => None,
        }
    }
}

/// Which part of an attack names the player (rules 508.1 and 508.5).
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum AttackedKind {
    /// The player is attacked: "attacking you".
    Player,
    /// The player or a planeswalker that the player controls is attacked.
    PlayerOrPlaneswalker,
    /// The player is the defending player of the attacker, whatever the
    /// attacker attacks.
    DefendingPlayer,
    /// An opponent of the player is attacked: "attacking your opponents".
    OpponentPlayer,
    /// An opponent of the player, or a planeswalker that such an opponent
    /// controls, is attacked.
    OpponentPlayerOrPlaneswalker,
    /// A battle is attacked, whoever controls or protects it. The player of
    /// the atom is not read.
    Battle,
    /// Some player is attacked, and not a planeswalker or a battle:
    /// "attacking a player". The player of the atom is not read.
    AnyPlayer,
}

impl AttackedKind {
    #[must_use]
    pub const fn tag(self) -> u8 {
        match self {
            Self::Player => 1,
            Self::PlayerOrPlaneswalker => 2,
            Self::DefendingPlayer => 3,
            Self::OpponentPlayer => 4,
            Self::OpponentPlayerOrPlaneswalker => 5,
            Self::Battle => 25,
            Self::AnyPlayer => 26,
        }
    }

    #[must_use]
    pub const fn from_tag(tag: u8) -> Option<Self> {
        match tag {
            1 => Some(Self::Player),
            2 => Some(Self::PlayerOrPlaneswalker),
            3 => Some(Self::DefendingPlayer),
            4 => Some(Self::OpponentPlayer),
            5 => Some(Self::OpponentPlayerOrPlaneswalker),
            25 => Some(Self::Battle),
            26 => Some(Self::AnyPlayer),
            _ => None,
        }
    }
}

/// Which side of a block the candidate is on (rule 509.1g and 509.1h).
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum BlockRole {
    /// The candidate is blocking the other object.
    Blocker,
    /// The candidate is blocked by the other object.
    Blocked,
}

impl BlockRole {
    #[must_use]
    pub const fn tag(self) -> u8 {
        match self {
            Self::Blocker => 1,
            Self::Blocked => 2,
        }
    }

    #[must_use]
    pub const fn from_tag(tag: u8) -> Option<Self> {
        match tag {
            1 => Some(Self::Blocker),
            2 => Some(Self::Blocked),
            _ => None,
        }
    }
}

/// An act of one object on another that the history of a turn records.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum PairAct {
    /// A creature blocks an attacking creature (rule 509.1).
    Blocks,
    /// A creature is tapped to crew a Vehicle (rule 702.122b).
    Crews,
    /// A creature is tapped to saddle a permanent (rule 702.171c).
    Saddles,
    /// A permanent deals damage to another object (rule 120.3).
    Damages,
    /// A creature blocks an attacking creature in the present combat.
    BlocksThisCombat,
    /// A creature is declared as an attacker in the present combat (rule
    /// 508.1). It acts on itself.
    AttacksThisCombat,
    /// A permanent deals combat damage to another object (rule 510.2).
    CombatDamage,
}

impl PairAct {
    /// Each damage pair is stored once. An unqualified damage test
    /// includes combat damage as well (rule 120.2).
    #[must_use]
    pub fn accepts(self, recorded: Self) -> bool {
        self == recorded || (self == Self::Damages && recorded == Self::CombatDamage)
    }

    #[must_use]
    pub const fn tag(self) -> u8 {
        match self {
            Self::Blocks => 1,
            Self::Crews => 2,
            Self::Saddles => 3,
            Self::Damages => 4,
            Self::BlocksThisCombat => 5,
            Self::AttacksThisCombat => 6,
            Self::CombatDamage => 7,
        }
    }

    #[must_use]
    pub const fn from_tag(tag: u8) -> Option<Self> {
        match tag {
            1 => Some(Self::Blocks),
            2 => Some(Self::Crews),
            3 => Some(Self::Saddles),
            4 => Some(Self::Damages),
            5 => Some(Self::BlocksThisCombat),
            6 => Some(Self::AttacksThisCombat),
            7 => Some(Self::CombatDamage),
            _ => None,
        }
    }
}

/// Which of the two objects of an act the candidate is.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum PairRole {
    /// The candidate acted on the partner.
    Actor,
    /// The partner acted on the candidate.
    Object,
}

impl PairRole {
    #[must_use]
    pub const fn tag(self) -> u8 {
        match self {
            Self::Actor => 1,
            Self::Object => 2,
        }
    }

    #[must_use]
    pub const fn from_tag(tag: u8) -> Option<Self> {
        match tag {
            1 => Some(Self::Actor),
            2 => Some(Self::Object),
            _ => None,
        }
    }
}

/// The players that a spell or ability on the stack targets (rule 115.1).
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum TargetedPlayers {
    /// Any player.
    Any,
    /// The player in this input.
    Player(u16),
    /// An opponent of the player in this input.
    OpponentOf(u16),
}

impl TargetedPlayers {
    #[must_use]
    pub const fn tag(self) -> u8 {
        match self {
            Self::Any => 1,
            Self::Player(_) => 2,
            Self::OpponentOf(_) => 3,
        }
    }

    #[must_use]
    pub const fn input(self) -> Option<u16> {
        match self {
            Self::Any => None,
            Self::Player(input) | Self::OpponentOf(input) => Some(input),
        }
    }
}

/// The kind of zone that a spell was cast from (rule 601.2a).
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum CastZone {
    Any,
    Hand,
    Graveyard,
    Exile,
    Library,
}

impl CastZone {
    #[must_use]
    pub const fn tag(self) -> u8 {
        match self {
            Self::Any => 1,
            Self::Hand => 2,
            Self::Graveyard => 3,
            Self::Exile => 4,
            Self::Library => 5,
        }
    }

    #[must_use]
    pub const fn from_tag(tag: u8) -> Option<Self> {
        match tag {
            1 => Some(Self::Any),
            2 => Some(Self::Hand),
            3 => Some(Self::Graveyard),
            4 => Some(Self::Exile),
            5 => Some(Self::Library),
            _ => None,
        }
    }
}

/// A fact about a spell or ability on the stack (rules 113.1 and 115.1). A
/// permanent or a card has none of them.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum StackFact {
    Spell,
    /// An activated ability.
    Activated,
    /// A triggered ability, reflexive or delayed ones included.
    Triggered,
    /// An activated or triggered ability.
    Ability,
    /// The spell or ability has exactly one target.
    SingleTarget,
    /// An activated ability with a loyalty cost (rule 606.2).
    Loyalty,
    /// A mana ability, which never uses the stack (rules 605.3b and 605.4a).
    Mana,
    /// At least this much mana was spent to cast the spell or to activate the
    /// ability. A copy spent none (rule 707.10).
    ManaSpentAtLeast(StackManaAmount),
}

/// An amount of mana that a fact of a stack object keeps in its tag.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct StackManaAmount(u8);

impl StackManaAmount {
    /// The tags from this one on are amounts. The smaller ones are facts
    /// without a number.
    const FIRST_TAG: u8 = 128;

    /// `None` for no mana, which is no test, and for more than a tag keeps.
    #[must_use]
    pub const fn new(amount: u8) -> Option<Self> {
        if amount == 0 || amount > u8::MAX - Self::FIRST_TAG {
            None
        } else {
            Some(Self(amount))
        }
    }

    #[must_use]
    pub const fn get(self) -> u8 {
        self.0
    }
}

impl StackFact {
    #[must_use]
    pub const fn tag(self) -> u8 {
        match self {
            Self::Spell => 1,
            Self::Activated => 2,
            Self::Triggered => 3,
            Self::Ability => 4,
            Self::SingleTarget => 5,
            Self::Loyalty => 6,
            Self::Mana => 7,
            Self::ManaSpentAtLeast(amount) => StackManaAmount::FIRST_TAG + amount.get(),
        }
    }

    #[must_use]
    pub const fn from_tag(tag: u8) -> Option<Self> {
        match tag {
            1 => Some(Self::Spell),
            2 => Some(Self::Activated),
            3 => Some(Self::Triggered),
            4 => Some(Self::Ability),
            5 => Some(Self::SingleTarget),
            6 => Some(Self::Loyalty),
            7 => Some(Self::Mana),
            StackManaAmount::FIRST_TAG.. => {
                match StackManaAmount::new(tag - StackManaAmount::FIRST_TAG) {
                    Some(amount) => Some(Self::ManaSpentAtLeast(amount)),
                    None => None,
                }
            }
            _ => None,
        }
    }
}

/// Whose zone the spell was cast from.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum CastZoneOwner {
    Any,
    /// The player who cast the spell.
    Caster,
    /// The player in this input.
    Player(u16),
}

impl CastZoneOwner {
    #[must_use]
    pub const fn tag(self) -> u8 {
        match self {
            Self::Any => 0,
            Self::Caster => 1,
            Self::Player(_) => 2,
        }
    }
}

/// Objects that are present as a predicate is tested.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum PresentSet {
    /// The permanents.
    Battlefield,
    /// The top card of each library.
    LibraryTops,
}

impl PresentSet {
    #[must_use]
    pub const fn tag(self) -> u8 {
        match self {
            Self::Battlefield => 0,
            Self::LibraryTops => 1,
        }
    }

    #[must_use]
    pub const fn from_tag(tag: u8) -> Option<Self> {
        match tag {
            0 => Some(Self::Battlefield),
            1 => Some(Self::LibraryTops),
            _ => None,
        }
    }
}

/// The most nodes one predicate admits.
pub const MAXIMUM_PREDICATE_NODES: usize = 64;
/// The deepest nesting of connectives one predicate admits.
pub const MAXIMUM_PREDICATE_DEPTH: usize = 8;

/// Conjunction, disjunction, negation and typed atoms over one object. An
/// atom that reads a value the program computes names an input of the
/// operation by position. Literal atoms carry the engine's runtime tags.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum ObjectPredicate {
    /// Every member holds.
    All(Vec<ObjectPredicate>),
    /// At least one member holds.
    Any(Vec<ObjectPredicate>),
    Not(Box<ObjectPredicate>),
    /// The object has one of these card types, as the runtime bits of the
    /// region card types: the five permanent types, battle, instant and
    /// sorcery.
    CardTypes(u8),
    /// The object has the supertype with this runtime tag.
    Supertype(i64),
    /// The object has the subtype in this input.
    Subtype(u16),
    /// The object has one of these colors, as runtime color bits. Each bit
    /// is a color word, which a text-changing effect can respell.
    Colors(u8),
    /// The object has no color (rule 105.2c). This is not a color word.
    Colorless,
    /// The object has the keyword with this runtime tag.
    Keyword(i64),
    /// The player in this input controls the object.
    ControlledBy(u16),
    /// An opponent of the player in this input controls the object.
    ControlledByOpponentOf(u16),
    /// The monarch controls the object (rule 725). Without a monarch no
    /// object qualifies.
    ControlledByMonarch,
    /// The player in this input owns the object.
    OwnedBy(u16),
    /// An opponent of the player in this input owns the object.
    OwnedByOpponentOf(u16),
    /// The candidate is the object in this input (rule 400.7).
    SameObject(u16),
    /// Compare the candidate's current characteristic or current controller's
    /// count with a fixed bound. A missing controller or count never matches.
    Compare {
        number: ObjectNumber,
        comparison: IntegerComparison,
        value: i64,
    },
    /// Compare the candidate's current characteristic with the integer in
    /// this input, a value the program computed before the selection (rule
    /// 608.2h). An object that is not a creature has no power or toughness,
    /// so no comparison of them holds (rule 208.3).
    CompareInput {
        number: ObjectNumber,
        comparison: IntegerComparison,
        input: u16,
    },
    /// The candidate's current characteristic is even when this input holds 0
    /// and odd when it holds 1, a value that the resolution chose. Zero is
    /// even. An object that is not a creature has no power or toughness, so
    /// neither holds (rule 208.3).
    ParityInput {
        number: ObjectNumber,
        input: u16,
    },
    /// A permanent with a counter, Equipment, or a friendly Aura (rule 700.9).
    Modified,
    /// True for at least one positive counter of any kind (rule 122).
    HasCounter,
    /// Compare the count of a named counter on the candidate. With no kind,
    /// compare the count of its counters of every kind together (rule 122.1).
    CounterCount {
        kind: Option<crate::CounterKind>,
        comparison: IntegerComparison,
        value: i64,
    },
    Token,
    Tapped,
    Attacking,
    Blocking,
    /// A semantic identity that the catalog resolves before selecting objects.
    CardName(Box<vizier_core::Hash256>),
    /// A card in a graveyard that a spell of this name counts as one of this
    /// name. Only such a spell reads it.
    CountsAsNamed(Box<vizier_core::Hash256>),
    /// The object is in this state.
    State(crate::ObjectStateFact),
    /// The object has the color, creature type, basic land type or card type
    /// that the object in input `source` chose as it entered (rule 607.2d).
    /// A source that left is read as it last was (rule 113.7a). While it has
    /// no recorded choice, the atom matches nothing, also under `Not`.
    ChosenBySource {
        kind: EntryValueKind,
        source: u16,
    },
    /// The object has the color in this input, which the resolution chose.
    HasColorInput(u16),
    /// The candidate is attached to an object that satisfies the member
    /// (rules 301.5 and 303.4). The member reads that host, not the
    /// candidate. A candidate that is attached to no object does not match.
    AttachedTo(Box<ObjectPredicate>),
    /// The candidate has a value of `quality` in common with what `with`
    /// names in this input (rules 105.2, 201.2a and 205). An object with no
    /// value, for example a colorless object for a color, shares nothing. An
    /// object that left is read as it last was (rule 608.2h). The values of a
    /// set are read once for all candidates.
    Shares {
        quality: SharedQuality,
        with: SharedWith,
        input: u16,
    },
    /// The candidate has a value of `quality` in common with some card in
    /// exile on the record of the source in this input (rules 201.2a and
    /// 607.2a). A rule of a permanent asks it, which holds no computed set.
    /// The cards are read once for each test.
    SharesWithExiled {
        quality: SharedQuality,
        input: u16,
    },
    /// The candidate has a value of `quality` in common with some object of
    /// `set` that satisfies the member (rules 105.2, 201.2a and 205). A rule
    /// or a target asks it, which holds no computed set, so the objects are
    /// found for each test. With `AnotherOf` the candidate is not one of
    /// them.
    SharesWithPresent {
        quality: SharedQuality,
        with: SharedWith,
        set: PresentSet,
        member: Box<ObjectPredicate>,
    },
    /// The candidate satisfies the member, and no permanent that satisfies it
    /// has a greater number, or with `highest` false a smaller one (rule
    /// 608.2h).
    ExtremeAmongPresent {
        number: ObjectNumber,
        highest: bool,
        member: Box<ObjectPredicate>,
    },
    /// The object has a keyword of this family.
    KeywordFamily(KeywordFamilyFact),
    /// The candidate is attacking, and the player in this input is what
    /// `defender` names of that attack.
    AttackingPlayer {
        defender: AttackedKind,
        input: u16,
    },
    /// The candidate and the object in this input are a blocker and the
    /// creature it blocks, in the order that `role` states.
    BlockRelation {
        role: BlockRole,
        input: u16,
    },
    /// The candidate is one of the objects of the set in this input.
    InSet {
        input: u16,
    },
    /// An Aura or other permanent that is attached to the player in this
    /// input (rule 303.4).
    AttachedToPlayer {
        input: u16,
    },
    /// Some permanent that is attached to the candidate satisfies the test
    /// (rules 301.5 and 303.4).
    HasAttached(Box<ObjectPredicate>),
    /// The candidate blocks, or is blocked by, some creature that the member
    /// matches (rule 509.1). The role is the side of the candidate.
    InBlockWith {
        role: BlockRole,
        member: Box<ObjectPredicate>,
    },
    /// This turn the candidate took the side `role` of `act` with some object
    /// that `partner` matches. The partner is read as it was at the act (rule
    /// 608.2i), so the member holds only atoms that the record answers.
    ActedWith {
        act: PairAct,
        role: PairRole,
        partner: Box<ObjectPredicate>,
    },
    /// This turn counters of this kind, or of any kind without one, were put
    /// on the candidate: by the player in this input if one is named (rule
    /// 122.6).
    CountersPut {
        by: Option<u16>,
        kind: Option<crate::CounterKind>,
    },
    /// The candidate is paired with a creature that the member matches
    /// (rule 702.95b).
    PairedWith(Box<ObjectPredicate>),
    /// Some permanent that the spell or ability targets satisfies the test.
    /// The targets are chosen as it is announced (rules 115.1 and 601.2c).
    TargetsPermanent(Box<ObjectPredicate>),
    /// The spell or ability targets one of these players.
    TargetsPlayer(TargetedPlayers),
    /// The candidate is a spell or ability on the stack with this fact.
    OnStack(StackFact),
    /// The candidate is an ability on the stack, and its source satisfies the
    /// member. The member reads the source, which is read as it last was when
    /// it left (rules 113.7a and 608.2h).
    AbilityOf(Box<ObjectPredicate>),
    /// The candidate is a spell that was cast from a zone of this kind, and
    /// by the player in input `by` when that is stated (rule 601.2). A copy
    /// of a spell was not cast (rule 707.10).
    CastFrom {
        zone: CastZone,
        owner: CastZoneOwner,
        by: Option<u16>,
    },
    /// The object in this input dealt damage to the candidate this turn
    /// (rule 120.3).
    DamagedThisTurnBy(u16),
    /// The candidate dealt damage this turn to the player in this input.
    DamagedPlayerThisTurn(u16),
    /// The candidate is a creature that convoked the spell that the object
    /// in this input is or was (rules 400.7d and 702.51). A creature that
    /// left the battlefield since is a new object, which did not (400.7).
    ConvokedSource(u16),
    /// The candidate has an activated ability that isn't a mana ability
    /// (rules 602.1 and 605.1a).
    NonManaActivatedAbility,
    /// The object has one of the five basic land types (rule 305.6). This is
    /// a fixed category and no subtype word, so a text change leaves it.
    HasBasicLandType,
    /// A fact of the card or token that represents the object, or of its
    /// printed mana cost.
    CardProperty(crate::CardProperty),
    /// The object has the card name in this input, which the resolution
    /// chose (rules 201.2 and 608.2d).
    HasCardNameInput(u16),
    /// The object has the deck card type in this input, which the resolution
    /// chose (rules 205.2a and 608.2d).
    HasCardTypeInput(u16),
    /// Mana from a source that satisfies the member was spent on the
    /// candidate (rules 106.3 and 601.2h). With `activation`, on the
    /// activated ability that is resolving, and no candidate is read
    /// (rule 602.2b). The member reads the source, as it last was when it
    /// left (rule 608.2h).
    ManaSpentFrom {
        activation: bool,
        source: Box<ObjectPredicate>,
    },
}

impl ObjectPredicate {
    /// The number of nodes, connectives included.
    #[must_use]
    pub fn nodes(&self) -> usize {
        1 + self.children().iter().map(Self::nodes).sum::<usize>()
    }

    /// The nesting depth of connectives; an atom has depth zero.
    #[must_use]
    pub fn depth(&self) -> usize {
        self.children()
            .iter()
            .map(|child| 1 + child.depth())
            .max()
            .unwrap_or(0)
    }

    /// The members of a connective, or the host test of an attachment.
    #[must_use]
    pub fn children(&self) -> &[ObjectPredicate] {
        match self {
            Self::All(members) | Self::Any(members) => members,
            Self::Not(member)
            | Self::AttachedTo(member)
            | Self::HasAttached(member)
            | Self::PairedWith(member)
            | Self::InBlockWith { member, .. }
            | Self::ActedWith {
                partner: member, ..
            }
            | Self::TargetsPermanent(member)
            | Self::AbilityOf(member)
            | Self::ManaSpentFrom { source: member, .. }
            | Self::SharesWithPresent { member, .. }
            | Self::ExtremeAmongPresent { member, .. } => std::slice::from_ref(member),
            Self::CardTypes(_)
            | Self::Supertype(_)
            | Self::Subtype(_)
            | Self::Colors(_)
            | Self::Colorless
            | Self::Keyword(_)
            | Self::ControlledBy(_)
            | Self::ControlledByOpponentOf(_)
            | Self::ControlledByMonarch
            | Self::SameObject(_)
            | Self::OwnedBy(_)
            | Self::OwnedByOpponentOf(_)
            | Self::Compare { .. }
            | Self::CompareInput { .. }
            | Self::ParityInput { .. }
            | Self::Modified
            | Self::HasCounter
            | Self::CounterCount { .. }
            | Self::CountersPut { .. }
            | Self::Token
            | Self::Tapped
            | Self::Attacking
            | Self::CardName(_)
            | Self::CountsAsNamed(_)
            | Self::State(_)
            | Self::ChosenBySource { .. }
            | Self::HasColorInput(_)
            | Self::Shares { .. }
            | Self::SharesWithExiled { .. }
            | Self::KeywordFamily(_)
            | Self::AttackingPlayer { .. }
            | Self::BlockRelation { .. }
            | Self::InSet { .. }
            | Self::AttachedToPlayer { .. }
            | Self::TargetsPlayer(_)
            | Self::OnStack(_)
            | Self::CastFrom { .. }
            | Self::DamagedThisTurnBy(_)
            | Self::ConvokedSource(_)
            | Self::DamagedPlayerThisTurn(_)
            | Self::NonManaActivatedAbility
            | Self::HasBasicLandType
            | Self::CardProperty(_)
            | Self::HasCardNameInput(_)
            | Self::HasCardTypeInput(_)
            | Self::Blocking => &[],
        }
    }

    /// Every input the node reads, with the type it requires. An atom can
    /// read two players: the caster and the owner of the zone.
    pub fn inputs(&self) -> impl Iterator<Item = (u16, ValueType)> {
        let owner = if let Self::CastFrom {
            owner: CastZoneOwner::Player(input),
            ..
        } = self
        {
            Some((*input, ValueType::Player))
        } else {
            None
        };
        self.input().into_iter().chain(owner)
    }

    /// The input an atom reads and the type it requires. [`Self::inputs`]
    /// also gives the second input of an atom that has one.
    #[must_use]
    pub const fn input(&self) -> Option<(u16, ValueType)> {
        match self {
            Self::SameObject(input)
            | Self::DamagedThisTurnBy(input)
            | Self::ConvokedSource(input)
            | Self::BlockRelation { input, .. }
            | Self::ChosenBySource { source: input, .. }
            | Self::SharesWithExiled { input, .. } => Some((*input, ValueType::Object)),
            Self::Shares { with, input, .. } => Some((*input, with.input_type())),
            Self::HasColorInput(input) => Some((*input, ValueType::Color)),
            Self::HasCardNameInput(input) => Some((*input, ValueType::CardName)),
            Self::HasCardTypeInput(input) => Some((*input, ValueType::Int)),
            Self::Subtype(input) => Some((*input, ValueType::Subtype)),
            Self::InSet { input } => Some((*input, ValueType::ObjectSet)),
            Self::TargetsPlayer(
                TargetedPlayers::Player(input) | TargetedPlayers::OpponentOf(input),
            )
            | Self::CastFrom {
                by: Some(input), ..
            }
            | Self::AttachedToPlayer { input }
            | Self::AttackingPlayer { input, .. }
            | Self::ControlledBy(input)
            | Self::ControlledByOpponentOf(input)
            | Self::DamagedPlayerThisTurn(input)
            | Self::CountersPut {
                by: Some(input), ..
            }
            | Self::OwnedBy(input)
            | Self::OwnedByOpponentOf(input) => Some((*input, ValueType::Player)),
            Self::CompareInput { input, .. } | Self::ParityInput { input, .. } => {
                Some((*input, ValueType::Int))
            }
            Self::All(_)
            | Self::Any(_)
            | Self::Not(_)
            | Self::AttachedTo(_)
            | Self::HasAttached(_)
            | Self::PairedWith(_)
            | Self::InBlockWith { .. }
            | Self::ActedWith { .. }
            | Self::ManaSpentFrom { .. }
            | Self::CardTypes(_)
            | Self::Supertype(_)
            | Self::Colors(_)
            | Self::Colorless
            | Self::Keyword(_)
            | Self::Compare { .. }
            | Self::Modified
            | Self::HasCounter
            | Self::CounterCount { .. }
            | Self::Token
            | Self::Tapped
            | Self::Attacking
            | Self::CardName(_)
            | Self::ControlledByMonarch
            | Self::CountsAsNamed(_)
            | Self::State(_)
            | Self::KeywordFamily(_)
            | Self::TargetsPermanent(_)
            | Self::TargetsPlayer(TargetedPlayers::Any)
            | Self::OnStack(_)
            | Self::AbilityOf(_)
            | Self::CastFrom { by: None, .. }
            | Self::CountersPut { by: None, .. }
            | Self::NonManaActivatedAbility
            | Self::HasBasicLandType
            | Self::CardProperty(_)
            | Self::SharesWithPresent { .. }
            | Self::ExtremeAmongPresent { .. }
            | Self::Blocking => None,
        }
    }

    /// Visit every node, parents before children.
    pub fn visit(&self, visit: &mut impl FnMut(&ObjectPredicate)) {
        visit(self);
        for child in self.children() {
            child.visit(visit);
        }
    }
}

#[cfg(test)]
mod damage_pair_tests {
    use super::PairAct;

    #[test]
    fn combat_damage_is_a_damage_pair_with_its_own_tag() {
        let combat = PairAct::CombatDamage;
        assert!(PairAct::Damages.accepts(combat));
        assert!(combat.accepts(combat));
        assert!(!combat.accepts(PairAct::Damages));
        assert!(!combat.accepts(PairAct::Blocks));
        assert_eq!(PairAct::from_tag(4), Some(PairAct::Damages));
        assert_eq!(PairAct::from_tag(7), Some(combat));
        assert_eq!(PairAct::from_tag(combat.tag()), Some(combat));
        assert_eq!(PairAct::from_tag(u8::MAX), None);
    }
}

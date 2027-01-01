#![forbid(clippy::wildcard_enum_match_arm)]
//! Typed region and candidate-selection vocabulary.

/// Bounds both alternative operands and candidate work in a single selection.
pub const MAXIMUM_SUBTYPE_ALTERNATIVES: usize = 12;
pub const MAXIMUM_OBJECT_SUBSETS: usize = 12;
pub const MAXIMUM_NAME_ALTERNATIVES: usize = 12;
pub const CARD_NAME_HASH_WORDS: usize = 4;
pub const MAXIMUM_MANA_VALUE_COMPARISONS: usize = 12;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ObjectRelationKind {
    CombatOpponent,
    CombatBandmate,
    Attachment,
    SharesCreatureType,
    CurrentBlockers,
    /// Creatures that blocked or were blocked by this incarnation this turn.
    CombatOpponentThisTurn,
    /// The permanents that the defending player of this attacking creature
    /// controls (rule 508.5). Empty for an object that is not attacking.
    DefendingPlayerPermanents,
    /// The permanents attached to this object (rule 301.5).
    Attachments,
    /// The other creature in this object's current pair (rule 702.95).
    Paired,
}

impl ObjectRelationKind {
    #[must_use]
    pub const fn runtime_tag(self) -> i64 {
        match self {
            Self::CombatOpponent => 1,
            Self::CombatBandmate => 2,
            Self::Attachment => 3,
            Self::SharesCreatureType => 4,
            Self::CurrentBlockers => 5,
            Self::CombatOpponentThisTurn => 6,
            Self::DefendingPlayerPermanents => 7,
            Self::Attachments => 8,
            Self::Paired => 9,
        }
    }

    #[must_use]
    pub const fn from_runtime_tag(tag: i64) -> Option<Self> {
        match tag {
            1 => Some(Self::CombatOpponent),
            2 => Some(Self::CombatBandmate),
            3 => Some(Self::Attachment),
            4 => Some(Self::SharesCreatureType),
            5 => Some(Self::CurrentBlockers),
            6 => Some(Self::CombatOpponentThisTurn),
            7 => Some(Self::DefendingPlayerPermanents),
            8 => Some(Self::Attachments),
            9 => Some(Self::Paired),
            _ => None,
        }
    }
}

/// Properties of a card's faces or its rules mana cost.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum CardProperty {
    DoubleFaced,
    ManaCostContainsX,
    /// The spell was cast with its kicker or multikicker paid (rule 702.33d).
    WasKicked,
    /// A double-faced permanent with its back face up (rule 701.27g).
    Transformed,
    /// The mana cost has a hybrid mana symbol (rule 107.4e).
    ManaCostContainsHybrid,
    /// The mana cost has a Phyrexian mana symbol (rule 107.4f).
    ManaCostContainsPhyrexian,
}

impl CardProperty {
    #[must_use]
    pub const fn runtime_tag(self) -> i64 {
        match self {
            Self::DoubleFaced => 1,
            Self::ManaCostContainsX => 2,
            Self::WasKicked => 3,
            Self::Transformed => 4,
            Self::ManaCostContainsHybrid => 5,
            Self::ManaCostContainsPhyrexian => 6,
        }
    }

    #[must_use]
    pub const fn from_runtime_tag(tag: i64) -> Option<Self> {
        match tag {
            1 => Some(Self::DoubleFaced),
            2 => Some(Self::ManaCostContainsX),
            3 => Some(Self::WasKicked),
            4 => Some(Self::Transformed),
            5 => Some(Self::ManaCostContainsHybrid),
            6 => Some(Self::ManaCostContainsPhyrexian),
            _ => None,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum RegionKind {
    Library,
    Hand,
    Graveyard,
    Battlefield,
    Stack,
    Exile,
    Command,
    Ante,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum SelectorKind {
    ObjectsInRegion,
    PlayersInTurnOrder,
    TargetsDamagedBySource,
    LegalTargets,
    ObjectsInRegionByCardType,
    ObjectsInRegionByCardTypeWithoutColor,
    ObjectsInRegionByBasicLandType,
    ObjectsInSetWithKeyword,
    ObjectsInSetWithoutKeyword,
    ObjectsInSetByCardType,
    ObjectsInSetWithoutCardType,
    ObjectsInSetControlledByPlayer,
    ObjectsInSetControlledByOpponent,
    /// Match the answer given by this object's owner in a public APNAP visit.
    ObjectsWithOwnersChosenType,
    /// Match the color given by this permanent's controller in the same order.
    ObjectsWithControllersChosenColor,
    ObjectsInSetWithSubtype,
    ObjectsInSetWithoutSubtype,
    TopLibraryCardsOfPlayers,
    TopObjectsInRegion,
    ObjectsInSetWithoutTokens,
    ObjectsInSetOwnedByPlayer,
    ObjectsInSetAttacking,
    RelatedObjectsOfObject,
    ObjectsInSetWithLeastPower,
    PlayersInSetWithUniqueGreatestLifeTotal,
    ObjectsInSetBlocking,
    LegalTargetsInGroup,
    ObjectsInSetWithOriginalExpansion,
    ObjectsInSetOtherThanObject,
    ObjectsInSetCreatedByObject,
    ObjectsInSetBlockedOnlyByObjectThisCombat,
    ObjectsInSetWithColor,
    ObjectsInSetTargetOrSharedColor,
    CardNameOptions,
    /// All colors, excluding the supplied color when there is one.
    ColorOptions,
    ObjectsInSetUntapped,
    BasicLandTypeOptions,
    ObjectsInSetTappedForAbilityThisTurn,
    TargetsFromObjects,
    BooleanOptions,
    /// Public question about a chosen name in a player's hand.
    HandNameGuessOptions,
    /// Public threshold, private single-card selection.
    ManaValueGuessOptions,
    ObjectsInSetNotControlledByPlayer,
    CreatureTypeOptions,
    ObjectsInSetSharingCreatureTypeWithAttachedObject,
    /// Nontargeting choices to which this Aura can legally attach.
    ObjectsInSetEnchantableByObject,
    /// The members of the first set that every member of the second set can
    /// be attached to (rules 301.5c, 303.4c and 701.3a). None for no
    /// attachment.
    ObjectsInSetAbleToHost,
    ObjectsEnchantableByObject,
    /// Form a set from two captured references, retaining equal references once.
    ObjectsFromPair,
    LandTypeOptions,
    /// Select the objects that received positive damage in the resolved proposal.
    ObjectsDealtDamage,
    DeathArrivalsOfCreaturesDamagedBySource,
    CounterKindsForTransfer,
    /// The kinds of counters on a permanent, for one removal of several: the
    /// inputs are the permanent, the number of removals, and the place of
    /// this one. There is no domain once the number is reached or no counter
    /// is left (rule 122.1).
    CounterKindsToRemove,
    /// Keep object incarnations in a target set in their first occurrence order.
    ObjectsFromTargets,
    ObjectsInSetWithSupertype,
    ObjectsInSetWithAnySubtype,
    ObjectsInSetWithBasicLandType,
    ObjectsInSetByCardNames,
    ObjectsInSetByManaValue,
    ObjectsInRegionWithoutCardType,
    ObjectsInSetWithoutSupertype,
    ObjectsInSetTapped,
    /// Keep the original incarnations that still occupy the given region.
    ObjectsInSetInRegion,
    /// Keep live candidates whose proposed zone move is permitted.
    ObjectsInSetCanMoveToRegion,
    ObjectsInSetByPower,
    /// Collect ordered subsets once in the order of their shared domain.
    UnionOfOrderedObjectSubsets,
    ObjectsInSetWithCardProperty,
    /// Public graveyard members in player order and then in region order.
    ObjectsInGraveyardsOfPlayers,
    /// Match any of the given region card types, including instant and sorcery.
    ObjectsInSetByRegionCardType,
    /// The members of the first set and then the other members of the second.
    ObjectSetUnion,
    /// The permanents and hand cards of a set that the resolving spell or
    /// ability can make their player give up.
    ObjectsThatMayBeGivenUp,
    /// The hand cards of each player, in player order and then in hand order.
    ObjectsInHandsOfPlayers,
    /// The domain of a choice among this many instructions.
    BranchOptions,
    /// Keep the members that still name their object (rule 400.7).
    PresentObjects,
    /// The sources of the abilities in a set on the stack, or that just left
    /// it (rule 113.7a). A spell adds nothing.
    SourcesOfAbilities,
    /// The cards in exile that are on the record of this object: those that
    /// its linked abilities exiled (rule 607.2a) and those that crafted it.
    /// The work is the length of that record, not the size of exile.
    ObjectsExiledWithObject,
    /// Each player in turn order, starting with the given player.
    PlayersInTurnOrderFrom,
    /// Each player of the game in turn order from the active player, also one
    /// who has left. A count of what players did keeps them (rule 800.4i).
    PlayersOfTheGame,
    /// The objects of a set in the turn order of their controllers, and then
    /// in the order of the set (rule 101.4).
    ObjectsByControllerInTurnOrder,
    /// The targets of a set in the turn order of the players: a player is its
    /// own, an object goes with its controller, and one player's targets keep
    /// their announced order (rules 101.4 and 608.2f).
    TargetsByControllerInTurnOrder,
    /// The domain of a choice among some colors.
    ColorSubsetOptions,
    /// The domain of a choice among the instructions that can be carried out
    /// now (rule 608.2d). Each input says it of one printed instruction.
    PossibleBranchOptions,
    /// Every player of the game.
    PlayerChoiceOptions,
    /// The opponents of the chooser.
    OpponentChoiceOptions,
    /// The numbers of energy counters that the chooser can pay.
    EnergyAmountOptions,
    /// The amounts of life that the chooser can pay.
    LifeAmountOptions,
    /// The card types allowed by a 9-bit `DeckCardType` mask input.
    CardTypeOptions,
    /// The contiguous integers in `[min, max]` (`0 <= min <= max <= 62`).
    NumberRangeOptions,
    /// The two numbers, to choose one of them.
    NumberPairOptions,
    /// The members of a set that are nearest the top of an ordered region,
    /// at most the count, from the top (rule 404.1). The work is linear in the
    /// size of the region.
    TopObjectsOfSetInRegion,
    /// The excess damage that the resolved proposal dealt to these objects
    /// (rule 120.10).
    ExcessDamageDealt,
    /// The owners of the objects of a set, each once, in turn order. A
    /// program holds them across the move of those objects (rules 701.24c
    /// and 701.24d). The work is linear in the set and the players.
    OwnersOfObjects,
    /// The members of a set that are in their owners' graveyards. The work
    /// is linear in the set.
    ObjectsInSetInGraveyards,
    /// The members of an ordered region that are nearest its bottom, at most
    /// the count, from the bottom (rule 401.1). The work is linear in the
    /// count.
    BottomObjectsInRegion,
    /// The members of an ordered region from its top through the last of the
    /// first N that the second set holds, or all members when it holds fewer:
    /// the cards that one reads until that many match. One pass over the
    /// region.
    TopObjectsThroughMatch,
    /// The plane cards among the cards of a planar deck in the set (rules
    /// 311 and 312).
    PlaneCardsInSet,
    /// The members of an ordered region from its top until their total mana
    /// value is at least the number, or all members. One pass over the
    /// region.
    TopObjectsThroughManaValue,
    /// One entry for each mana that a source paid (rules 106.3 and 601.2h).
    /// With one integer input, the payment that cast the resolving spell or
    /// the source of the resolving ability. With no input, the payment of the
    /// activation that resolves. One pass over the payments.
    SpentManaSources,
}

impl SelectorKind {
    #[must_use]
    pub const fn tag(self) -> u8 {
        match self {
            Self::ObjectsInRegion => 1,
            Self::PlayersInTurnOrder => 2,
            Self::TargetsDamagedBySource => 31,
            Self::LegalTargets => 3,
            Self::ObjectsInRegionByCardType => 4,
            Self::ObjectsInRegionByCardTypeWithoutColor => 29,
            Self::ObjectsInRegionByBasicLandType => 5,
            Self::ObjectsInSetWithKeyword => 6,
            Self::ObjectsInSetWithoutKeyword => 7,
            Self::ObjectsInSetByCardType => 24,
            Self::ObjectsInSetWithoutCardType => 32,
            Self::CardNameOptions => 25,
            Self::ColorOptions => 26,
            Self::ObjectsInSetWithColor => 28,
            Self::ObjectsInSetTargetOrSharedColor => 39,
            Self::BasicLandTypeOptions => 30,
            Self::CreatureTypeOptions => 38,
            Self::ObjectsInSetControlledByPlayer => 8,
            Self::ObjectsInSetControlledByOpponent => 36,
            Self::ObjectsInSetWithSubtype => 9,
            Self::ObjectsInSetWithoutSubtype => 10,
            Self::TopLibraryCardsOfPlayers => 40,
            Self::TopObjectsInRegion => 11,
            Self::ObjectsInSetWithoutTokens => 12,
            Self::ObjectsInSetOwnedByPlayer => 13,
            Self::ObjectsInSetAttacking => 14,
            Self::RelatedObjectsOfObject => 15,
            Self::ObjectsInSetWithLeastPower => 16,
            Self::PlayersInSetWithUniqueGreatestLifeTotal => 17,
            Self::ObjectsInSetBlocking => 18,
            Self::LegalTargetsInGroup => 19,
            Self::ObjectsInSetWithOriginalExpansion => 20,
            Self::ObjectsInSetOtherThanObject => 21,
            Self::ObjectsInSetCreatedByObject => 22,
            Self::ObjectsInSetBlockedOnlyByObjectThisCombat => 23,
            Self::ObjectsInSetUntapped => 27,
            Self::ObjectsInSetTappedForAbilityThisTurn => 33,
            Self::TargetsFromObjects => 34,
            Self::BooleanOptions => 35,
            Self::HandNameGuessOptions => 70,
            Self::ManaValueGuessOptions => 71,
            Self::ObjectsInSetNotControlledByPlayer => 37,
            Self::ObjectsInSetSharingCreatureTypeWithAttachedObject => 41,
            Self::ObjectsInSetEnchantableByObject => 42,
            Self::ObjectsEnchantableByObject => 43,
            Self::ObjectsFromPair => 44,
            Self::LandTypeOptions => 45,
            Self::ObjectsDealtDamage => 46,
            Self::DeathArrivalsOfCreaturesDamagedBySource => 47,
            Self::CounterKindsForTransfer => 48,
            Self::CounterKindsToRemove => 215,
            Self::ObjectsFromTargets => 49,
            Self::ObjectsInSetWithSupertype => 50,
            Self::ObjectsInSetWithAnySubtype => 51,
            Self::ObjectsInSetWithBasicLandType => 52,
            Self::ObjectsInSetByCardNames => 53,
            Self::ObjectsInSetByManaValue => 54,
            Self::ObjectsInRegionWithoutCardType => 55,
            Self::ObjectsInSetWithoutSupertype => 56,
            Self::ObjectsInSetTapped => 57,
            Self::ObjectsInSetInRegion => 58,
            Self::ObjectsInSetCanMoveToRegion => 59,
            Self::ObjectsInSetByPower => 60,
            Self::UnionOfOrderedObjectSubsets => 61,
            Self::ObjectsInSetWithCardProperty => 62,
            Self::ObjectsInGraveyardsOfPlayers => 63,
            Self::ObjectsInSetByRegionCardType => 64,
            Self::ObjectSetUnion => 65,
            Self::ObjectsThatMayBeGivenUp => 254,
            Self::ObjectsInHandsOfPlayers => 66,
            Self::BranchOptions => 67,
            Self::ObjectsWithOwnersChosenType => 68,
            Self::ObjectsWithControllersChosenColor => 69,
            Self::PresentObjects => 116,
            Self::SourcesOfAbilities => 231,
            Self::ObjectsExiledWithObject => 178,
            Self::PlayersInTurnOrderFrom => 162,
            Self::PlayersOfTheGame => 236,
            Self::ObjectsByControllerInTurnOrder => 163,
            Self::TargetsByControllerInTurnOrder => 164,
            Self::ColorSubsetOptions => 190,
            Self::PossibleBranchOptions => 188,
            Self::PlayerChoiceOptions => 189,
            Self::OpponentChoiceOptions => 214,
            Self::EnergyAmountOptions => 249,
            Self::LifeAmountOptions => 250,
            Self::CardTypeOptions => 243,
            Self::NumberRangeOptions => 244,
            Self::NumberPairOptions => 253,
            Self::TopObjectsOfSetInRegion => 179,
            Self::ExcessDamageDealt => 198,
            Self::OwnersOfObjects => 202,
            Self::ObjectsInSetInGraveyards => 158,
            Self::BottomObjectsInRegion => 240,
            Self::TopObjectsThroughMatch => 241,
            Self::PlaneCardsInSet => 251,
            Self::TopObjectsThroughManaValue => 242,
            Self::SpentManaSources => 252,
            Self::ObjectsInSetAbleToHost => 225,
        }
    }

    #[must_use]
    pub const fn from_tag(tag: u8) -> Option<Self> {
        match tag {
            1 => Some(Self::ObjectsInRegion),
            2 => Some(Self::PlayersInTurnOrder),
            31 => Some(Self::TargetsDamagedBySource),
            3 => Some(Self::LegalTargets),
            4 => Some(Self::ObjectsInRegionByCardType),
            5 => Some(Self::ObjectsInRegionByBasicLandType),
            6 => Some(Self::ObjectsInSetWithKeyword),
            7 => Some(Self::ObjectsInSetWithoutKeyword),
            8 => Some(Self::ObjectsInSetControlledByPlayer),
            36 => Some(Self::ObjectsInSetControlledByOpponent),
            37 => Some(Self::ObjectsInSetNotControlledByPlayer),
            9 => Some(Self::ObjectsInSetWithSubtype),
            10 => Some(Self::ObjectsInSetWithoutSubtype),
            11 => Some(Self::TopObjectsInRegion),
            12 => Some(Self::ObjectsInSetWithoutTokens),
            13 => Some(Self::ObjectsInSetOwnedByPlayer),
            14 => Some(Self::ObjectsInSetAttacking),
            15 => Some(Self::RelatedObjectsOfObject),
            16 => Some(Self::ObjectsInSetWithLeastPower),
            17 => Some(Self::PlayersInSetWithUniqueGreatestLifeTotal),
            18 => Some(Self::ObjectsInSetBlocking),
            19 => Some(Self::LegalTargetsInGroup),
            20 => Some(Self::ObjectsInSetWithOriginalExpansion),
            21 => Some(Self::ObjectsInSetOtherThanObject),
            22 => Some(Self::ObjectsInSetCreatedByObject),
            23 => Some(Self::ObjectsInSetBlockedOnlyByObjectThisCombat),
            24 => Some(Self::ObjectsInSetByCardType),
            32 => Some(Self::ObjectsInSetWithoutCardType),
            25 => Some(Self::CardNameOptions),
            26 => Some(Self::ColorOptions),
            27 => Some(Self::ObjectsInSetUntapped),
            33 => Some(Self::ObjectsInSetTappedForAbilityThisTurn),
            34 => Some(Self::TargetsFromObjects),
            35 => Some(Self::BooleanOptions),
            70 => Some(Self::HandNameGuessOptions),
            71 => Some(Self::ManaValueGuessOptions),
            28 => Some(Self::ObjectsInSetWithColor),
            29 => Some(Self::ObjectsInRegionByCardTypeWithoutColor),
            30 => Some(Self::BasicLandTypeOptions),
            38 => Some(Self::CreatureTypeOptions),
            39 => Some(Self::ObjectsInSetTargetOrSharedColor),
            40 => Some(Self::TopLibraryCardsOfPlayers),
            41 => Some(Self::ObjectsInSetSharingCreatureTypeWithAttachedObject),
            42 => Some(Self::ObjectsInSetEnchantableByObject),
            43 => Some(Self::ObjectsEnchantableByObject),
            44 => Some(Self::ObjectsFromPair),
            45 => Some(Self::LandTypeOptions),
            46 => Some(Self::ObjectsDealtDamage),
            47 => Some(Self::DeathArrivalsOfCreaturesDamagedBySource),
            48 => Some(Self::CounterKindsForTransfer),
            215 => Some(Self::CounterKindsToRemove),
            49 => Some(Self::ObjectsFromTargets),
            50 => Some(Self::ObjectsInSetWithSupertype),
            51 => Some(Self::ObjectsInSetWithAnySubtype),
            52 => Some(Self::ObjectsInSetWithBasicLandType),
            53 => Some(Self::ObjectsInSetByCardNames),
            54 => Some(Self::ObjectsInSetByManaValue),
            55 => Some(Self::ObjectsInRegionWithoutCardType),
            56 => Some(Self::ObjectsInSetWithoutSupertype),
            57 => Some(Self::ObjectsInSetTapped),
            58 => Some(Self::ObjectsInSetInRegion),
            59 => Some(Self::ObjectsInSetCanMoveToRegion),
            60 => Some(Self::ObjectsInSetByPower),
            61 => Some(Self::UnionOfOrderedObjectSubsets),
            62 => Some(Self::ObjectsInSetWithCardProperty),
            63 => Some(Self::ObjectsInGraveyardsOfPlayers),
            64 => Some(Self::ObjectsInSetByRegionCardType),
            65 => Some(Self::ObjectSetUnion),
            254 => Some(Self::ObjectsThatMayBeGivenUp),
            66 => Some(Self::ObjectsInHandsOfPlayers),
            67 => Some(Self::BranchOptions),
            68 => Some(Self::ObjectsWithOwnersChosenType),
            69 => Some(Self::ObjectsWithControllersChosenColor),
            116 => Some(Self::PresentObjects),
            231 => Some(Self::SourcesOfAbilities),
            178 => Some(Self::ObjectsExiledWithObject),
            162 => Some(Self::PlayersInTurnOrderFrom),
            236 => Some(Self::PlayersOfTheGame),
            163 => Some(Self::ObjectsByControllerInTurnOrder),
            164 => Some(Self::TargetsByControllerInTurnOrder),
            188 => Some(Self::PossibleBranchOptions),
            189 => Some(Self::PlayerChoiceOptions),
            214 => Some(Self::OpponentChoiceOptions),
            249 => Some(Self::EnergyAmountOptions),
            250 => Some(Self::LifeAmountOptions),
            243 => Some(Self::CardTypeOptions),
            244 => Some(Self::NumberRangeOptions),
            253 => Some(Self::NumberPairOptions),
            190 => Some(Self::ColorSubsetOptions),
            179 => Some(Self::TopObjectsOfSetInRegion),
            198 => Some(Self::ExcessDamageDealt),
            202 => Some(Self::OwnersOfObjects),
            158 => Some(Self::ObjectsInSetInGraveyards),
            240 => Some(Self::BottomObjectsInRegion),
            241 => Some(Self::TopObjectsThroughMatch),
            251 => Some(Self::PlaneCardsInSet),
            242 => Some(Self::TopObjectsThroughManaValue),
            252 => Some(Self::SpentManaSources),
            225 => Some(Self::ObjectsInSetAbleToHost),
            _ => None,
        }
    }
}

#[test]
fn public_guess_selector_tags_reject_unknowns() {
    for (selector, tag) in [
        (SelectorKind::HandNameGuessOptions, 70),
        (SelectorKind::ManaValueGuessOptions, 71),
    ] {
        assert_eq!(selector.tag(), tag);
        assert_eq!(SelectorKind::from_tag(tag), Some(selector));
    }
    assert_eq!(SelectorKind::from_tag(255), None);
}

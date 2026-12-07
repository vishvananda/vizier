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
            _ => None,
        }
    }
}

/// Properties of a card's faces or its rules mana cost.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CardProperty {
    DoubleFaced,
    ManaCostContainsX,
}

impl CardProperty {
    #[must_use]
    pub const fn runtime_tag(self) -> i64 {
        match self {
            Self::DoubleFaced => 1,
            Self::ManaCostContainsX => 2,
        }
    }

    #[must_use]
    pub const fn from_runtime_tag(tag: i64) -> Option<Self> {
        match tag {
            1 => Some(Self::DoubleFaced),
            2 => Some(Self::ManaCostContainsX),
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
    ColorOptions,
    ObjectsInSetUntapped,
    BasicLandTypeOptions,
    ObjectsInSetTappedForAbilityThisTurn,
    TargetsFromObjects,
    BooleanOptions,
    ObjectsInSetNotControlledByPlayer,
    CreatureTypeOptions,
    ObjectsInSetSharingCreatureTypeWithAttachedObject,
    /// Nontargeting choices to which this Aura can legally attach.
    ObjectsInSetEnchantableByObject,
    ObjectsEnchantableByObject,
    /// Form a set from two captured references, retaining equal references once.
    ObjectsFromPair,
    LandTypeOptions,
    /// Select the objects that received positive damage in the resolved proposal.
    ObjectsDealtDamage,
    DeathArrivalsOfCreaturesDamagedBySource,
    CounterKindsForTransfer,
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
            Self::ObjectsInSetNotControlledByPlayer => 37,
            Self::ObjectsInSetSharingCreatureTypeWithAttachedObject => 41,
            Self::ObjectsInSetEnchantableByObject => 42,
            Self::ObjectsEnchantableByObject => 43,
            Self::ObjectsFromPair => 44,
            Self::LandTypeOptions => 45,
            Self::ObjectsDealtDamage => 46,
            Self::DeathArrivalsOfCreaturesDamagedBySource => 47,
            Self::CounterKindsForTransfer => 48,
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
            _ => None,
        }
    }
}

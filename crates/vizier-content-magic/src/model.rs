use std::collections::{BTreeMap, BTreeSet};
use std::marker::PhantomData;

use vizier_core::DenseId;
use vizier_rules::{CaptureSpec, Program, Ruleset, SemanticNamespace};

mod activation;
#[path = "model_additional_cost.rs"]
mod additional_cost;
#[path = "model_casting.rs"]
mod casting;
#[path = "model_catalog_error.rs"]
mod catalog_error;
#[path = "model_cost_list.rs"]
mod cost_list;
#[path = "model_counter.rs"]
mod counter;
#[path = "model_gift.rs"]
mod gift;
pub(crate) mod loyalty;
#[cfg(test)]
pub(crate) use counter::assert_counter_kind_runtime_tags;
#[path = "model_damage_watch.rs"]
mod damage_watch;
#[path = "model_keyword.rs"]
mod keyword;
#[cfg(test)]
#[path = "model_keyword_double_strike_tests.rs"]
pub(crate) mod keyword_double_strike_tests;
#[path = "model_keyword_hexproof_from.rs"]
mod keyword_hexproof_from;
#[cfg(test)]
#[path = "model_keyword_hexproof_tests.rs"]
pub(crate) mod keyword_hexproof_tests;
#[cfg(test)]
#[path = "model_keyword_phasing_tests.rs"]
pub(crate) mod keyword_phasing_tests;
#[cfg(test)]
#[path = "model_keyword_shadow_tests.rs"]
pub(crate) mod keyword_shadow_tests;
#[path = "model_number.rs"]
mod number;
#[path = "model_splice.rs"]
mod splice;
#[path = "model_subgame.rs"]
mod subgame;
#[path = "model_supertype.rs"]
mod supertype;
mod targeting_ability_source;
#[path = "model_trigger.rs"]
mod trigger;

pub use activation::{
    ActivationAuthority, ActivationCostAdjustment, ActivationCostCount, ActivationCostDirection,
    ActivationManaCost, ActivationTargetNumber, ActivationTiming,
};
pub use additional_cost::{
    AdditionalCostDefinition, BeholdQuality, CostAmount, DiscardAlternative, LibraryTopDestination,
    ObjectlessAlternative, PermanentAlternative, RevealedCard,
};
pub use casting::{CardCastingRestriction, MutateDefinition, VariableMaximum};
pub use catalog_error::CatalogError;
pub use cost_list::{
    CostListAct, CostListPart, CostObjectRelation, MAXIMUM_COST_LIST_OBJECTS, cost_list_part,
    cost_list_parts_payable, cost_list_payable,
};
pub use counter::{CounterKind, SourceCounterCostDefinition};
pub use damage_watch::{
    DamageDealer, DamageKindFilter, DamageRecorded, DamageWatch, DamageWatchGrouping,
    DamagedPlayers,
};
pub use gift::GiftKind;
#[cfg(test)]
pub(crate) use gift::tests::stable_gift_tags_roundtrip_and_refuse_unknown_values;
pub use keyword::GrantedKeyword;
pub use keyword_hexproof_from::HexproofFromQuality;
pub use loyalty::LoyaltyCost;
pub use number::{NumberExpr, NumberQuery, NumberVariable};
pub use splice::{SpliceDefinition, SpliceQualification};
pub use subgame::{ResolutionSubgameDefinition, SubgameDeckSource, SubgameResultPlayers};
pub use supertype::Supertype;
pub use targeting_ability_source::TargetingAbilitySource;
pub use trigger::{
    AttackGroupDefenders, ObjectAct, PlayerAction, PriorCasts, ResolutionNumberChoiceDefinition,
    ResolutionNumberExpression, ResolutionObjectChoiceDefinition, ResolutionObjectDefinition,
    ResolutionPaymentCost, ResolutionPaymentDefinition, ResolutionPaymentOutcome,
    ResolutionPaymentRepetition, ResolutionPermanentSelectionDefinition,
    ResolutionSacrificeChooser, ResolutionSacrificeDefinition, ResolutionSacrificeOutcome,
    SelectionPredicateDefinition, SourceTapCondition, SpellCastQualifier, StackCauseKind,
    TriggerActivationCostFilter, TriggerActivationKindFilter, TriggerCapture,
    TriggerConditionDefinition, TriggerControllerScope, TriggerDefinition, TriggerEventKind,
    TriggerObservationCondition, TriggerStep, TriggerSubject, TriggerUseLimit,
    ZoneChangeReasonFilter, activation_keyword, trigger_use_limit,
};

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct EntryCharacteristicsOptionSpec {
    pub power: i64,
    pub toughness: i64,
    pub add_subtype: Option<String>,
    pub keywords: Vec<GrantedKeyword>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TriggerPlayer {
    AbilityController,
    /// An opponent of the ability controller. When the engine has multiple
    /// opponents, the first participating opponent in turn order is used.
    OpponentOfAbilityController,
    /// Offer an optional resolution payment to opponents in APNAP order.
    /// Advance after a decline and stop after the first successful payment.
    FirstWillingOpponent,
    SubjectController,
    /// The player recorded as performing the observed event.
    EventActor,
    ActivePlayer,
    AnyPlayer,
    TargetOwner {
        target_group: u16,
    },
    /// The player chosen for a player target group.
    ///
    /// `TargetOwner` reads the owner of a targeted object; this reads a
    /// targeted player directly, so an ability can name a player without
    /// routing through an object it does not target.
    TargetPlayer {
        target_group: u16,
    },
    DefendingPlayer,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum StaticControllerScope {
    Any,
    SourceController,
    EnchantedPlayer,
    OpponentOfSourceController,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum StaticObjectRelation {
    Any,
    Source,
    OtherThanSource,
    /// A token permanent, with no further source relation.
    Token,
    /// A token permanent other than the source incarnation.
    OtherTokenThanSource,
    /// A nontoken permanent, with no further source relation.
    Nontoken,
    /// A nontoken permanent other than the source incarnation.
    OtherNontokenThanSource,
    AttachedToSource,
    ChosenCreatureType,
    /// Both members of the source's pair; selects nothing while unpaired.
    PairedWithSource,
    /// Selects permanents with at least one Aura attached, regardless of which Aura.
    EnchantedByAnyAura,
    /// At least one Equipment is attached, regardless of its controller.
    EquippedByAnyEquipment,
    /// A spell cast by this source's controller, including its casting election.
    SpellsCastBySourceController(SpellGrantFilter),
    /// A card in the graveyard belonging to this source's controller.
    CardsInSourceControllerGraveyard,
    /// Permanents of the color that the source chose as it entered.
    ChosenColor,
    /// The permanent that the source chose as it entered (rule 607.2d).
    ChosenObject,
    /// The objects in a set of zones, whether or not they are permanents
    /// (rules 113.6 and 613.1).
    InZones(StaticZoneDomain),
}

#[path = "model_static_zones.rs"]
mod static_zones;
pub use static_zones::{StaticZoneDomain, StaticZoneSubject, StaticZones};

#[path = "model_spell_grant.rs"]
mod spell_grant;
pub use spell_grant::SpellGrantFilter;

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum CharacteristicCount {
    /// Colored symbols in this object's current mana cost.
    OwnManaSymbols(ManaColor),
    /// Colored symbols in cards in this controller's graveyard.
    ControllerGraveyardManaSymbols(ManaColor),
    /// Colored symbols in this controller's permanents.
    ControllerPermanentManaSymbols(ManaColor),
    /// Colors among cards still exiled as materials for this incarnation.
    CraftedMaterialColors,
    /// Distinct colors among the source controller's permanents.
    SourceControllerColors,
    /// Whether that set contains this color (zero or one).
    SourceControllerColor(ManaColor),
    /// Whether any permanent controlled by the source's controller has just this color.
    SourceControllerMonocolor(ManaColor),
    CraftedMaterialColor(ManaColor),
    BattlefieldCreaturesNamedSource,
    /// Creature permanents controlled by the source's current controller (owner off battlefield).
    SourceControllerCreatures,
    SourceControllerNonWallCreatures,
    SourceControllerSwamps,
    SourceControllerOrAttackingDefenderForests,
    OpponentsArtifacts,
    /// Artifact permanents controlled by the source's current controller.
    SourceControllerArtifacts,
    /// Enchantments controlled by the source, including the source itself.
    SourceControllerEnchantments,
    /// Creatures controlled by the player the source's entry choice named.
    ChosenPlayerCreatures,
    /// Creature cards in every graveyard in the source's game.
    AllGraveyardCreatureCards,
    /// Cards in every graveyard in the source's game, regardless of type.
    AllGraveyardCards,
    /// Cards in the graveyard of the source's current controller.
    SourceControllerGraveyardCards,
    OpponentsSwamps,
    /// White nontoken permanents controlled by the source's opponents plus
    /// white cards in those opponents' graveyards.
    OpponentsWhiteNontokenPermanentsAndGraveyardCards,
    /// Nontoken permanents of the source's chosen color controlled by the
    /// active player.
    ActivePlayerChosenColorNontokenPermanents,
    /// The mana that was spent to cast this spell (rule 601.2h). A copy and an
    /// object that is no spell had none.
    ManaSpentToCast,
    SourceControllerForests,
    /// Land permanents controlled by the source's current controller.
    SourceControllerLands,
    SourceControllerSnowLands,
    /// Distinct basic land types among lands controlled by the source's controller.
    SourceControllerBasicLandTypes,
    /// Artifact cards in every graveyard in the source's game.
    AllGraveyardArtifactCards,
    /// Instant and/or sorcery cards in the source controller's graveyard, each once.
    SourceControllerGraveyardInstantOrSorceryCards,
    /// Distinct card types among cards in every graveyard in the source's game.
    AllGraveyardCardTypes,
    /// Creature cards in this object's current controller's graveyard.
    SourceControllerGraveyardCreatureCards,
    /// Cards in the source controller's hand.
    SourceControllerHandSize,
    /// Aura and Equipment permanents attached to this object.
    AttachedAurasAndEquipment,
    /// Other creature permanents on the battlefield sharing at least one
    /// creature type with this object (rules 205.3m and 613.1g).
    OtherCreaturesSharingCreatureType,
    /// Other creature permanents controlled by this object's controller that
    /// have the same name as this object (rule 201.2a).
    OtherControlledCreaturesSharingName,
    /// Equipment permanents attached to this object (rule 301.5).
    AttachedEquipment,
    /// The colors of this object, which layer 5 sets (rules 105.2 and 613.1).
    OwnColors,
    /// Total bushido value of this object.
    OwnBushidoValue,
}

/// A numeric value derived while an object's characteristics are evaluated.
///
/// This remains independent from the characteristic lane that consumes the
/// value. For example, the same count expression can define power, toughness,
/// or both without making the count query power/toughness-specific.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum CharacteristicExpression {
    Constant(i64),
    Count(CharacteristicCount),
    /// Permanents other than the source with this exact subtype on the battlefield.
    OtherBattlefieldSubtype(String),
    StoredInteger {
        slot: u16,
        default: i64,
    },
    EntryLifePaid,
    Add(Box<Self>, Box<Self>),
    Subtract(Box<Self>, Box<Self>),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum UntapRestrictionSubject {
    Source,
    AttachedObject,
    SourceIfCounter {
        counter: CounterKind,
    },
    AttachedObjectIfSourceCounter {
        counter: CounterKind,
    },
    SourceIfAttackedDuringControllersLastTurn,
    AttachedObjectIfAttackedDuringControllersLastTurn,
    CreaturePowerAtLeast {
        minimum_power: i64,
    },
    PermanentTypeAndColor {
        permanent_type: PermanentType,
        color: ManaColor,
    },
    PermanentTypeAndBasicLandType {
        permanent_type: PermanentType,
        land_type: BasicLandType,
    },
    CreatureWithoutKeyword {
        keyword: GrantedKeyword,
    },
    PermanentsWithCounter {
        counter: CounterKind,
    },
    PermanentTypeAndKeyword {
        permanent_type: PermanentType,
        keyword: GrantedKeyword,
    },
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum PermanentType {
    Artifact,
    Creature,
    Enchantment,
    Land,
    Planeswalker,
}

/// Card types for typed region selection.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum RegionCardType {
    Permanent(PermanentType),
    Battle,
    Instant,
    Sorcery,
}

impl RegionCardType {
    pub const ALL: [Self; 8] = [
        Self::Permanent(PermanentType::Artifact),
        Self::Permanent(PermanentType::Creature),
        Self::Permanent(PermanentType::Enchantment),
        Self::Permanent(PermanentType::Land),
        Self::Permanent(PermanentType::Planeswalker),
        Self::Battle,
        Self::Instant,
        Self::Sorcery,
    ];

    /// All card types that can be permanents, including Battle.
    pub const PERMANENT_MASK: u8 = Self::Permanent(PermanentType::Artifact).runtime_bit()
        | Self::Battle.runtime_bit()
        | Self::Permanent(PermanentType::Creature).runtime_bit()
        | Self::Permanent(PermanentType::Enchantment).runtime_bit()
        | Self::Permanent(PermanentType::Land).runtime_bit()
        | Self::Permanent(PermanentType::Planeswalker).runtime_bit();

    #[must_use]
    pub const fn oracle_name(self) -> &'static str {
        match self {
            Self::Permanent(kind) => kind.oracle_name(),
            Self::Battle => "Battle",
            Self::Instant => "Instant",
            Self::Sorcery => "Sorcery",
        }
    }

    #[must_use]
    pub const fn runtime_bit(self) -> u8 {
        match self {
            Self::Permanent(kind) => kind.runtime_bit(),
            Self::Battle => 1 << 5,
            Self::Instant => 1 << 6,
            Self::Sorcery => 1 << 7,
        }
    }
}

/// Magic card type names that identify permanents in a catalog or zone.
pub const MAGIC_PERMANENT_CARD_TYPES: [&str; 6] = [
    "Artifact",
    "Battle",
    "Creature",
    "Enchantment",
    "Land",
    "Planeswalker",
];

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum BasicLandType {
    Plains,
    Island,
    Swamp,
    Mountain,
    Forest,
}

pub const MAXIMUM_ACTIVATION_CONDITIONS: usize = 8;

/// One numeric value that can constrain whether a player may activate an
/// ability. Timing remains a separate lane so a condition can compose with
/// any activation window.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum ActivationConditionValue {
    ActivatorGraveyardSubtype(SubtypeId),
    ActivatorHandSize,
    ActivatorControlsCreatureWithFlying,
    ActivatorCreatureTotalPower,
    ActivatorDistinctCreaturePowerCount,
    ActivatorControlsCreaturePowerAtLeast(i64),
    CreatureCardsAboveSource,
    SourceIsBlocked,
    /// Whether this object was declared as an attacker during the current turn.
    SourceAttackedThisTurn,
    SourceClassLevel,
    SourceCounterCount(CounterKind),
    ActivatorControlsSnowLand,
    ActivatorControlsSnowMountain,
    DefendingPlayerControlsSnowLand,
    AttachedObjectIsWhite,
    /// Whether the activating player has the city's blessing in this game.
    ActivatorHasCitysBlessing,
    /// Effective power of this incarnation before paying activation costs.
    SourcePower,
    SourceIsAttacking,
    CreaturesDiedThisTurn,
    ActivatorAttackedThisTurn,
    ActivatorGraveyardCardTypes,
    /// Highest count held by a single participating opponent.
    MaximumOpponentPoison,
    ActivatorSpellsCastThisTurn(Option<crate::SpellCastQualifier>),
    ActivatorObjectCount(ActivationObjectCount),
    /// The ability's condition program accepts its source and the activating
    /// player. The program is `AbilityPrograms::condition`.
    AbilityConditionProgram,
}

/// The exact zone and qualifier for a counted activation condition.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum ActivationObjectCount {
    GraveyardCards,
    ControlledCardType(PermanentType),
    ControlledSnowPermanents,
    ControlledColor(ManaColor),
    /// Any one of the listed basic land types, regardless of supertype.
    ControlledLandTypes(u8),
}

impl ActivationObjectCount {
    #[must_use]
    pub const fn encoding(self) -> [u8; 2] {
        match self {
            Self::GraveyardCards => [1, 0],
            Self::ControlledCardType(kind) => [2, kind.runtime_bit()],
            Self::ControlledSnowPermanents => [3, 0],
            Self::ControlledColor(color) => [4, color.runtime_bit()],
            Self::ControlledLandTypes(mask) => [5, mask],
        }
    }

    #[must_use]
    pub fn from_encoding(bytes: [u8; 2]) -> Option<Self> {
        match bytes {
            [1, 0] => Some(Self::GraveyardCards),
            [2, bit] => PermanentType::ALL
                .into_iter()
                .find(|kind| kind.runtime_bit() == bit)
                .map(Self::ControlledCardType),
            [3, 0] => Some(Self::ControlledSnowPermanents),
            [4, bit] => ManaColor::from_runtime_bit(bit).map(Self::ControlledColor),
            [5, mask] if mask & !0b1_1111 == 0 && matches!(mask.count_ones(), 1 | 2) => {
                Some(Self::ControlledLandTypes(mask))
            }
            _ => None,
        }
    }

    #[must_use]
    pub fn accepts_bound(self, comparison: vizier_rules::IntegerComparison, operand: i64) -> bool {
        use vizier_rules::IntegerComparison::{
            Equal, GreaterThan, GreaterThanOrEqual, LessThan, LessThanOrEqual, NotEqual,
        };

        if let Self::ControlledLandTypes(_) = self {
            return comparison == GreaterThanOrEqual
                && operand == 1
                && Self::from_encoding(self.encoding()) == Some(self);
        }
        match comparison {
            GreaterThanOrEqual => {
                self != Self::ControlledColor(ManaColor::Colorless)
                    && (1..=i64::from(u16::MAX)).contains(&operand)
            }
            Equal => operand == 0 && self == Self::ControlledCardType(PermanentType::Creature),
            NotEqual | LessThan | LessThanOrEqual | GreaterThan => false,
        }
    }
}

/// A conjunctive activation-legality predicate evaluated before costs are
/// paid. Multiple conditions on one activation must all hold.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct ActivationCondition {
    pub value: ActivationConditionValue,
    pub comparison: vizier_rules::IntegerComparison,
    pub operand: i64,
}

pub const MAXIMUM_MANA_SPEND_RESTRICTIONS: usize = 8;

#[path = "model_mana_spend.rs"]
mod mana_spend;
pub use mana_spend::{
    MAXIMUM_MANA_SPEND_VALUE, ManaSpendFact, ManaSpendQuality, ManaSpendQualitySpec,
};

#[path = "model_mana_predicate.rs"]
mod mana_predicate;
pub use mana_predicate::{
    MAXIMUM_MANA_SPEND_RIDERS, ManaPayments, ManaRiderEffect, ManaRiderSpell, ManaSpendAlternative,
    ManaSpendAtom, ManaSpendLiteral, ManaSpendPredicateSpec, ManaSpendRider, ManaSpendSubjectFact,
    ManaSpendTerm, mana_spend_terms,
};

#[path = "model_mana_wording.rs"]
mod mana_wording;
pub use mana_wording::{ManaWord, mana_spend_label, mana_spend_name, mana_spend_sentence};

/// Source-level description of one restriction carried by mana produced by an
/// ability. Card types are resolved through the finished catalog before play.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
#[expect(
    clippy::large_enum_variant,
    reason = "a compile-time value of at most a few entries for each ability"
)]
pub enum ManaSpendRestrictionSpec {
    /// A limit on the cost a unit pays, which no term of a payment can state.
    NotForGenericCosts,
    /// What the unit can pay for, and what it does to that.
    Predicate(ManaSpendPredicateSpec),
}

/// Catalog-level predicate attached to each mana unit produced by an ability.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum ManaSpendRestrictionDefinition {
    NotForGenericCosts,
    /// One literal of a predicate. All `Term` entries on a unit form one
    /// disjunction of their groups.
    Term(ManaSpendTerm<ManaSpendQuality>),
    /// No restriction: what the mana does to the spell it pays for.
    Rider(ManaSpendRider<ManaSpendQuality, CardTypeId>),
    /// No restriction: what produced the mana, noted as it was produced, for
    /// a spell that asks (CR 106.6).
    ProducedBy(ManaProducer),
}

/// What a spell can ask of the permanent that produced its mana.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum ManaProducer {
    BasicLand,
    Creature,
}

/// What a spell says of the mana that pays for it (CR 601.2h).
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum SpellManaSource {
    /// No mana can be spent; only what stands for mana pays.
    NoMana,
    /// Only mana that this kind of permanent produced.
    Only(ManaProducer),
}

impl SpellManaSource {
    /// The operand of the restriction that states the rule.
    #[must_use]
    pub const fn operand(self) -> i64 {
        match self {
            Self::NoMana => 0,
            Self::Only(ManaProducer::BasicLand) => 1,
            Self::Only(ManaProducer::Creature) => 2,
        }
    }

    #[must_use]
    pub const fn from_operand(value: i64) -> Option<Self> {
        match value {
            0 => Some(Self::NoMana),
            1 => Some(Self::Only(ManaProducer::BasicLand)),
            2 => Some(Self::Only(ManaProducer::Creature)),
            _ => None,
        }
    }
}

impl PermanentType {
    pub const ALL: [Self; 5] = [
        Self::Artifact,
        Self::Creature,
        Self::Enchantment,
        Self::Land,
        Self::Planeswalker,
    ];

    #[must_use]
    pub const fn oracle_name(self) -> &'static str {
        match self {
            Self::Artifact => "Artifact",
            Self::Creature => "Creature",
            Self::Enchantment => "Enchantment",
            Self::Land => "Land",
            Self::Planeswalker => "Planeswalker",
        }
    }

    #[must_use]
    pub const fn runtime_bit(self) -> u8 {
        match self {
            Self::Artifact => 1 << 0,
            Self::Creature => 1 << 1,
            Self::Enchantment => 1 << 2,
            Self::Land => 1 << 3,
            Self::Planeswalker => 1 << 4,
        }
    }
}

impl BasicLandType {
    pub const ALL: [Self; 5] = [
        Self::Plains,
        Self::Island,
        Self::Swamp,
        Self::Mountain,
        Self::Forest,
    ];

    #[must_use]
    pub const fn oracle_name(self) -> &'static str {
        match self {
            Self::Plains => "Plains",
            Self::Island => "Island",
            Self::Swamp => "Swamp",
            Self::Mountain => "Mountain",
            Self::Forest => "Forest",
        }
    }

    #[must_use]
    pub const fn landwalk_name(self) -> &'static str {
        match self {
            Self::Plains => "Plainswalk",
            Self::Island => "Islandwalk",
            Self::Swamp => "Swampwalk",
            Self::Mountain => "Mountainwalk",
            Self::Forest => "Forestwalk",
        }
    }

    #[must_use]
    pub const fn runtime_bit(self) -> u8 {
        match self {
            Self::Plains => 1 << 0,
            Self::Island => 1 << 1,
            Self::Swamp => 1 << 2,
            Self::Mountain => 1 << 3,
            Self::Forest => 1 << 4,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum Layout {
    Adventure,
    ArtSeries,
    Augment,
    Case,
    Class,
    DoubleFacedToken,
    Emblem,
    Flip,
    FrontCard,
    Host,
    Leveler,
    Meld,
    ModalDfc,
    Mutate,
    Normal,
    Planar,
    Prepare,
    Prototype,
    Saga,
    Scheme,
    Split,
    Token,
    Transform,
    Vanguard,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ComponentKind {
    ComboPiece,
    MeldPart,
    MeldResult,
    Token,
}

macro_rules! semantic_id {
    ($key:ident, $id:ident) => {
        #[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
        pub enum $key {}
        pub type $id = DenseId<$key>;
    };
}

pub use vizier_core::CardDefId;
semantic_id!(TokenDefKey, TokenDefId);
semantic_id!(FaceDefKey, FaceDefId);
semantic_id!(AbilityDefKey, AbilityDefId);
semantic_id!(CostExprKey, CostExprId);
semantic_id!(ProgramKey, ProgramId);
semantic_id!(SupertypeKey, SupertypeId);
semantic_id!(CardTypeKey, CardTypeId);
semantic_id!(SubtypeKey, SubtypeId);
semantic_id!(KeywordAbilityKey, KeywordAbilityId);
semantic_id!(MechanicKey, MechanicId);
semantic_id!(CardNameKey, CardNameId);
semantic_id!(ComponentDefKey, ComponentDefId);
semantic_id!(PrintingKey, PrintingId);

pub use vizier_content_text::AbilityKind;

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum AbilityZone {
    Any,
    Library,
    Hand,
    Battlefield,
    Graveyard,
    Stack,
    Exile,
    Command,
    Ante,
    Sideboard,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ZonePredicate {
    pub zones: Vec<AbilityZone>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum AbilityTrait {
    ManaAbility,
    LoyaltyAbility,
    CharacteristicDefining,
    SpellAbility,
    TriggeredAbility,
    StaticAbility,
    AuraSpell,
    UsesAttachedObject,
    TargetsEqualChosenX,
    Rampage,
    /// Fixes X as the spell is cast to the number of artifact and/or creature
    /// cards in an opponent's graveyard, instead of letting its controller
    /// choose the value.
    ChosenXEqualsOpponentGraveyardArtifactOrCreatureCount,
    /// Divides the chosen X among the targets of its first target group, using
    /// the division its controller announced with the spell.
    DistributesChosenXAmongTargets,
    /// Divides a number that the game counts as the ability is announced.
    /// It is the computed bound of the group that it is divided among, and
    /// the announced shares record it (rule 601.2d).
    DistributesCountAmongTargets,
    /// The same, and the shares need not add up to the counted number.
    DistributesUpToCountAmongTargets,
    /// Each chosen mode targets a player that no other chosen mode targets
    /// (rule 700.2).
    ModesTargetDifferentPlayers,
    /// Attaches the permanent chosen in its first target group to the
    /// permanent chosen in its second, which must differ from the current
    /// host (CR 701.3d).
    AttachesTargetToTarget,
    /// Keyword Equip: attach this Equipment to its targeted creature.
    Equip,
    /// CR 702.151: either activation of reconfigure; the source ceases to be
    /// a creature while attached, including when another effect attaches it.
    Reconfigure,
    CardNameSelfReference,
    /// Oracle uses the part of the source name before its first comma.
    ShortCardNameSelfReference,
    /// The ability's controller chooses whether it applies at all, as a
    /// "you may" trigger does. Declining applies none of its effects.
    OptionalResolution,
    /// Select one of the stored branches while the activated ability resolves.
    ChooseModesOnResolution,
    /// Ability supplied by a Class at this level and every higher level.
    ClassLevel(u32),
    /// CR 702.169: this ability functions only while its source is solved.
    Solved,
    /// An ability of a level symbol exists only within its inclusive counter band.
    LevelRange {
        minimum: u32,
        maximum: Option<u32>,
    },
    /// Consume this ability instance's trigger allowance at event observation.
    TriggerOnceEachTurn,
    /// "This ability triggers only once": one use for as long as its source
    /// is this object.
    TriggerOnlyOnce,
    /// "This ability triggers only twice each turn": this many uses, two or
    /// more.
    TriggerTimesEachTurn(u32),
    /// "This ability still resolves if its target becomes illegal": rule
    /// 608.2b does not remove it. It still cannot act on an illegal target.
    ResolvesWithIllegalTargets,
    /// "X can't be 0": the announced X of an activation is at least 1
    /// (rule 107.3a).
    XNotZero,
    /// The objects that the activation cost takes are tested together
    /// (rule 601.2h).
    ChosenCostObjects(CostObjectRelation),
}

/// Candidate source for a target's object predicate (rules 115.1 and
/// 404.1), or the kind of object a trigger's event names. The domain
/// constrains both announcement and revalidation.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TargetObjectDomain {
    Permanent,
    Graveyard,
    ControllerGraveyard,
    /// A spell on the stack (rule 112.1).
    Spell,
    /// A spell on the stack or a permanent, as one target (rule 115.1).
    SpellOrPermanent,
    /// A player, or a creature, planeswalker or battle that the predicate
    /// admits (rule 115.4).
    PermanentOrPlayer,
    /// The same, where the player must be an opponent.
    PermanentOrOpponent,
    /// A player, or a permanent of any type that the predicate admits:
    /// "target permanent or player".
    AnyPermanentOrPlayer,
    /// The same, where the player must be an opponent.
    AnyPermanentOrOpponent,
    /// A card in exile on the record of the source (rule 607.2a).
    ExiledWithSource,
    /// The color identity of the controller's commanders (rule 903.4). It
    /// names no object; only a mana color choice reads it.
    CommanderIdentity,
    /// A face-up card in exile (rules 115.2 and 406.3).
    Exile,
}

impl TargetObjectDomain {
    /// Stable target-predicate tags. Tag 94 retains its original encoding.
    #[must_use]
    pub const fn predicate_tag(self) -> u8 {
        match self {
            Self::Permanent => 94,
            Self::Graveyard => 95,
            Self::ControllerGraveyard => 96,
            Self::Spell => 97,
            Self::SpellOrPermanent => 100,
            Self::PermanentOrPlayer => 101,
            Self::PermanentOrOpponent => 102,
            Self::ExiledWithSource => 106,
            Self::CommanderIdentity => 107,
            Self::Exile => 111,
            Self::AnyPermanentOrPlayer => 141,
            Self::AnyPermanentOrOpponent => 171,
        }
    }

    #[must_use]
    pub const fn from_predicate_tag(tag: u8) -> Option<Self> {
        match tag {
            94 => Some(Self::Permanent),
            95 => Some(Self::Graveyard),
            96 => Some(Self::ControllerGraveyard),
            97 => Some(Self::Spell),
            100 => Some(Self::SpellOrPermanent),
            101 => Some(Self::PermanentOrPlayer),
            102 => Some(Self::PermanentOrOpponent),
            106 => Some(Self::ExiledWithSource),
            107 => Some(Self::CommanderIdentity),
            111 => Some(Self::Exile),
            141 => Some(Self::AnyPermanentOrPlayer),
            171 => Some(Self::AnyPermanentOrOpponent),
            _ => None,
        }
    }
}

/// A value of the announcing ability that an input atom of a target's
/// object predicate reads.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum TargetPredicateInput {
    /// The source of the announcing ability, including its generation.
    Source,
    /// The object that the departed source became when it left its zone
    /// (rule 400.7). "Another card" after "when this dies" excludes it.
    SourceSuccessor,
    /// The object that the object of the event became when it left its zone,
    /// as "another" after "when a creature dies" excludes it.
    EventSuccessor,
    /// The player who controls the ability.
    Controller,
    Subtype(SubtypeId),
    /// The X that the ability announced (rule 107.3a).
    ChosenX,
    /// The count that a read-only program of the source and the controller
    /// leaves in a register. The engine runs it as it reads the predicate
    /// (rules 601.2c and 608.2b).
    Counted {
        program: crate::ProgramId,
        register: u16,
    },
    /// The player of the event that the trigger observed: the first player
    /// that the ability stored (rules 603.2 and 603.7c).
    EventPlayer,
    /// The amount of the event that the trigger observed: the first number
    /// that the ability stored (rules 603.2 and 603.7c). Only a count of
    /// targets reads it.
    EventAmount,
    /// The defending player of the source's attack (rules 508.5 and
    /// 508.5a). Without one, nothing is a legal target.
    DefendingPlayer,
    /// The player whose turn it is (rule 102.1).
    ActivePlayer,
    /// A number of the object of the event that the trigger observed, as it
    /// is or was last known (rules 603.7c and 608.2h): the first object that
    /// the ability stored.
    EventObject(vizier_rules::ObjectNumber),
    /// Cards in the current target candidate's controller's graveyard,
    /// read separately for each candidate (rules 601.2c and 608.2b).
    ControllerGraveyardSize,
    /// The number of times the source was kicked, as the object is or was
    /// last known (rules 702.33d and 400.7d). Only a count of targets reads
    /// it.
    SourceTimesKicked,
    /// "Twice X": the announced X times a printed factor, plus a printed
    /// number (rules 107.3a and 601.2c). Only a count of targets reads it.
    ScaledX {
        times: u8,
        plus: u8,
    },
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum TargetPredicate {
    /// A spell or an ability on the stack.
    StackObject(crate::StackObjectTarget),
    /// Every object selected for the group must have the same controller.
    SameController(Box<TargetPredicate>),
    /// Every object selected for the group must have the same owner, as
    /// cards "from a single graveyard" do.
    SameOwner(Box<TargetPredicate>),
    /// Each target satisfies `inner`, and the chosen targets hold `relation`.
    Related {
        relation: crate::TargetRelation<TargetPredicateInput>,
        inner: Box<TargetPredicate>,
    },
    /// Each target satisfies `inner`, and the group holds at most the number
    /// that `count` reads as the targets are chosen (rules 601.2b and
    /// 601.2c): "up to X targets".
    UpToCount {
        count: TargetPredicateInput,
        inner: Box<TargetPredicate>,
    },
    /// An object in a specified domain that satisfies the engine's predicate. Input atoms
    /// read `inputs` by position. This form replaces the card-shaped
    /// permanent predicates as their consumers move to node lowering.
    ObjectMatching {
        domain: crate::TargetObjectDomain,
        predicate: vizier_rules::ObjectPredicate,
        inputs: Vec<TargetPredicateInput>,
    },
    /// "Target spell or nonland permanent", "target permanent or suspended
    /// card": one target over several kinds of object (rule 115.1). An object
    /// is legal when it is of the domain of one kind and satisfies that
    /// kind's predicate. Input atoms of all kinds read `inputs` by position.
    KindsMatching {
        kinds: Vec<(crate::TargetObjectDomain, vizier_rules::ObjectPredicate)>,
        inputs: Vec<TargetPredicateInput>,
    },
    Any,
    Player,
    CreatureOrPlaneswalker,
    PlayerOrPlaneswalker,
    PlayerAttackedThisTurn,
    /// A player whom the program accepts. It reads the source of the ability,
    /// its controller and the player in question, and it changes nothing. The
    /// engine runs it for each player as the target is chosen and again as
    /// the ability resolves (rules 601.2c and 608.2b).
    PlayerHolding {
        program: crate::ProgramId,
    },
    OpponentPlayer,
    OpponentPlayerOrPlaneswalker,
    Spell,
    SpellWithSingleTarget,
    SpellNoncreature,
    SpellWithSingleTargetAtChosenXHalfManaValue,
    Permanent,
    NonCommanderCreature,
    PermanentNotEnchanted,
    /// A creature with at least one Aura other than the source attached to it.
    CreatureWithAttachedAura,
    FaceDownCreature,
    PermanentTypesOtherThanAttachedObject(Vec<CardTypeId>),
    PermanentTypes(Vec<CardTypeId>),
    /// An artifact, legendary permanent, or Saga.
    Historic,
    SnowLand,
    ActivatedOrTriggeredAbility,
    ActivatedAbilityFromSourceTypes(Vec<CardTypeId>),
    GiftConditionalSpellTypes(Vec<CardTypeId>),
    OpponentPermanentTypes(Vec<CardTypeId>),
    SpellTypes(Vec<CardTypeId>),
    SpellSubtypes(Vec<SubtypeId>),
    SpellTargetingSourceControllerPermanent {
        card_types: Vec<CardTypeId>,
        subtypes: Vec<SubtypeId>,
    },
    SpellCharacteristics {
        required_types: Vec<CardTypeId>,
        controller: TargetControllerRelation,
        excluding_abilities_from_other_sources: Option<TargetingAbilitySource>,
    },
    AttackingOrBlockingCreature,
    SpellCardTypesTargetingSourceControllerPermanent {
        card_types: Vec<CardTypeId>,
        aura_subtype: Option<SubtypeId>,
    },
    BlockingCreature,
    BlockingCreatureControlledBy(TargetControllerRelation),
    BlockedAttackingCreature,
    CreatureBlockedBySource,
    CreatureBlockingOrBlockedBySource,
    CreatureDealtDamageThisTurn,
    /// A current permanent of one of these types that entered this turn.
    /// When set, `tokens_only` additionally requires a token incarnation.
    PermanentEnteredThisTurn {
        card_types: Vec<CardTypeId>,
        tokens_only: bool,
    },
    DefendingPlayerCreature,
    AttackingSourceControllerCreature {
        excluded_keywords: Vec<KeywordAbilityId>,
    },
    DefendingPlayerPermanentTypes(Vec<CardTypeId>),
    TappedCreature,
    TappedCreatureControlledBy(TargetControllerRelation),
    UntappedCreatureControlledBy(TargetControllerRelation),
    CreaturePowerAtMost(i64),
    CreaturePowerToughness {
        power: i64,
        toughness: i64,
    },
    CreatureToughnessAtMost {
        maximum: i64,
        controller: TargetControllerRelation,
    },
    PermanentColors(Vec<ManaColor>),
    PermanentTypeColors {
        card_types: Vec<CardTypeId>,
        colors: Vec<ManaColor>,
    },
    PermanentSubtypes(Vec<SubtypeId>),
    PermanentTypesOrSubtypes {
        card_types: Vec<CardTypeId>,
        subtypes: Vec<SubtypeId>,
    },
    PermanentWithoutSubtypes(Vec<SubtypeId>),
    ActivePlayerContinuousCreatureWithoutSubtypes(Vec<SubtypeId>),
    PermanentCharacteristics {
        required_types: Vec<CardTypeId>,
        required_supertypes: Vec<SupertypeId>,
        required_subtypes: Vec<SubtypeId>,
        required_keywords: Vec<KeywordAbilityId>,
        required_colors: Vec<ManaColor>,
        excluded_types: Vec<CardTypeId>,
        excluded_colors: Vec<ManaColor>,
        excluded_supertypes: Vec<SupertypeId>,
        excluded_subtypes: Vec<SubtypeId>,
        excluded_keywords: Vec<KeywordAbilityId>,
        controller: TargetControllerRelation,
        owner: TargetOwnerRelation,
        nontoken: bool,
        attacking: Option<bool>,
        exclude_source: bool,
        comparisons: Vec<TargetCharacteristicComparison>,
    },
    WhiteEnchantmentWithoutCumulativeUpkeep,
    PermanentWithoutKeyword {
        required_types: Vec<CardTypeId>,
        keyword: KeywordAbilityId,
    },
    SourceControllerPermanentTypes(Vec<CardTypeId>),
    PermanentAttachedToTypes {
        required_subtypes: Vec<SubtypeId>,
        attached_to_types: Vec<CardTypeId>,
    },
    PermanentTypesMatchingTarget {
        target_group: u16,
        matching_types: Vec<CardTypeId>,
    },
    CreatureWithoutSharedTypesWithTarget {
        target_group: u16,
    },
    PermanentOtherThanTarget {
        target_group: u16,
    },
    PermanentTypesOtherThanTarget {
        target_group: u16,
        card_types: Vec<CardTypeId>,
    },
    PermanentAttachedToTypesByController {
        required_subtypes: Vec<SubtypeId>,
        attached_to_types: Vec<CardTypeId>,
        controller: TargetControllerRelation,
    },
    ObjectNumericComparison(TargetNumericComparison),
    TeamworkConditionalManaValue {
        types: Vec<CardTypeId>,
        maximum: i64,
    },
    SpellColors(Vec<ManaColor>),
    SpellTargetingSource,
    SpellOrPermanent,
    SpellOrPermanentColors(Vec<ManaColor>),
    SpellOrPermanentColorsConditional(Vec<ManaColor>),
    SpellOrCreatureColors(Vec<ManaColor>),
    /// A card in the controller's library with the source's mana value (CR 702.53).
    SourceControllerLibraryCardWithSourceManaValue,
    /// A creature card in the controller's library with the source's mana
    /// value (CR 702.71).
    SourceControllerLibraryCreatureCardWithSourceManaValue,
    SourceControllerGraveyardCreatureWithMutate,
    SourceControllerZoneCards {
        zone: AbilityZone,
        card_types: Vec<CardTypeId>,
    },
    SourceControllerZoneCardsWithColors {
        zone: AbilityZone,
        card_types: Vec<CardTypeId>,
        colors: Vec<ManaColor>,
    },
    SourceControllerZoneCreatureCardsWithAnySubtype {
        zone: AbilityZone,
        subtypes: Vec<SubtypeId>,
    },
    SourceControllerZoneCardsWithAnySubtype {
        zone: AbilityZone,
        subtypes: Vec<SubtypeId>,
    },
    SourceControllerZoneCardsWithTypesAndManaValue {
        zone: AbilityZone,
        card_types: Vec<CardTypeId>,
        maximum_mana_value: u32,
    },
    SourceControllerZoneCardsWithSubtypesAndManaValue {
        zone: AbilityZone,
        card_types: Vec<CardTypeId>,
        required_subtypes: Vec<SubtypeId>,
        maximum_mana_value: u32,
    },
    ZoneCards {
        zone: AbilityZone,
        card_types: Vec<CardTypeId>,
        required_supertypes: Vec<SupertypeId>,
        required_subtypes: Vec<SubtypeId>,
    },
    TargetPlayerZoneCards {
        zone: AbilityZone,
        card_types: Vec<CardTypeId>,
        player_target_group: u16,
    },
    CapturedCombatDamageGraveyardSpell,
    /// A creature currently controlled by the player in a captured damage observation.
    CapturedDamageRecipientCreature,
    AnteCard,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum TargetControllerRelation {
    Any,
    SourceController,
    OpponentOfSourceController,
    ControllerControlsBasicLand(BasicLandType),
    NotSourceController,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum TargetOwnerRelation {
    Any,
    SourceController,
    OpponentOfSourceController,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum TargetCharacteristic {
    Power,
    Toughness,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum TargetComparison {
    LessThan,
    LessThanOrEqual,
    Equal,
    GreaterThanOrEqual,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub struct TargetCharacteristicComparison {
    pub target: TargetCharacteristic,
    pub comparison: TargetComparison,
    pub source: TargetCharacteristic,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum TargetObjectRole {
    Spell,
    Permanent,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum TargetNumericValue {
    ManaValue,
    Power,
    Toughness,
    Counter(CounterKind),
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TargetNumericComparison {
    pub role: TargetObjectRole,
    pub required_types: Vec<CardTypeId>,
    pub value: TargetNumericValue,
    pub comparison: TargetComparison,
    pub operand: NumberExpr,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TargetCountCostIncreaseDefinition {
    pub free_targets: u16,
    pub cost: CostExprId,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TargetGroupDefinition {
    /// Bound the announced target maximum by counters on the source before costs.
    pub maximum_source_counter: Option<crate::CounterKind>,
    pub minimum: u16,
    pub maximum: u16,
    pub predicate: TargetPredicate,
    pub distinct: bool,
    pub chooser: TargetChooser,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TargetChooser {
    AbilityController,
    /// Repeat a controller-chosen group once for each opponent, bound to that player.
    AbilityControllerForEachOpponent,
    /// One controller-chosen group for each player, bound to that player.
    AbilityControllerForEachPlayer,
    OpponentChosenByAbilityController,
    /// The player of the event that the trigger observed: "of their choice"
    /// (rules 603.3d and 115.1).
    EventPlayer,
    /// The player who controls, or last controlled, the object of that event.
    EventObjectController,
    /// The defending player of the source's attack (rule 508.5).
    DefendingPlayer,
    /// Nobody chooses: the game draws one of the legal targets as the ability
    /// is put on the stack ("chosen at random", rules 601.2c and 603.3d).
    Random,
    /// The player who controls the object that the controller chose for the
    /// first target: "that opponent chooses" (rules 115.1 and 601.2c).
    ControllerOfFirstTarget,
}

/// Where an activated ability moves its source while paying the cost.
/// Tapping remains an independent cost component.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ActivationSourceDisposition {
    None,
    Sacrifice,
    Exile,
    Discard,
    /// Discarding the source to activate cycling or typecycling (702.29).
    Cycle,
}

impl ActivationSourceDisposition {
    #[must_use]
    pub const fn discards_source(self) -> bool {
        matches!(self, Self::Discard | Self::Cycle)
    }

    #[must_use]
    pub const fn leaves_battlefield(self) -> bool {
        !matches!(self, Self::None)
    }

    #[must_use]
    pub const fn is_sacrifice(self) -> bool {
        matches!(self, Self::Sacrifice)
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ActivationDefinition {
    pub loyalty_cost: Option<LoyaltyCost>,
    pub mana_cost: Option<CostExprId>,
    pub dynamic_mana_cost: Option<ActivationManaCost>,
    pub variable_mana_cost_counter: Option<CounterKind>,
    /// "X is ...": the number that this program states is the only X that
    /// the ability can announce (rule 107.3c).
    pub variable_mana_cost_value: Option<StatedX>,
    pub taps_source: bool,
    pub untaps_source: bool,
    pub source_disposition: ActivationSourceDisposition,
    pub source_counter_cost: Option<SourceCounterCostDefinition>,
    pub is_mana_ability: bool,
    /// Stored-integer slot that receives the kind of mana spent for this
    /// activation. The slot remains attached to this exact object existence.
    pub notes_mana_kind_slot: Option<u16>,
    pub mana_kind_choices: Vec<ManaKind>,
    pub mana_spend_restrictions: Vec<ManaSpendRestrictionDefinition>,
    pub timing: ActivationTiming,
    pub conditions: Vec<ActivationCondition>,
    pub tracking: ActivationTracking,
    pub authority: ActivationAuthority,
    /// The ability's own change to its generic mana cost.
    pub cost_adjustment: Option<ActivationCostAdjustment>,
    /// The mana kind is one of `mana_kind_choices` that is also a color of a
    /// permanent that the predicate accepts (rule 106.7). With no such color
    /// the ability makes no mana.
    pub mana_colors_among: Option<TargetPredicate>,
}

impl ActivationDefinition {
    /// The tap state that this ability's source symbol requests when paid.
    #[must_use]
    pub const fn source_symbol_tap_state(&self) -> Option<bool> {
        if self.untaps_source {
            Some(false)
        } else if self.taps_source {
            Some(true)
        } else {
            None
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ActivationTracking {
    None,
    ThisAbilityThisTurn,
    OnceEachTurn,
    /// An ordinary activation limited to one use per object incarnation.
    OncePerObject,
    /// Each exhaust ability can be activated once on this object incarnation.
    Exhaust,
    AtMostEachTurn(u32),
    AtMostEachTurnByControlledSnowBasicLand(BasicLandType),
    /// CR 702.193: once per object, with an entry-turn mana-cost reduction.
    PowerUp,
}

impl ActivationTracking {
    #[must_use]
    pub const fn tracks_object_lifetime(self) -> bool {
        matches!(self, Self::OncePerObject | Self::Exhaust | Self::PowerUp)
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct StaticContribution {
    pub program: ProgramId,
    pub layer: Option<u16>,
    pub selector: StaticSelectorDefinition,
    pub condition: Option<crate::PermanentSetCondition>,
    /// The count that a change of power and toughness multiplies.
    pub value: Option<StaticContributionValue>,
}

/// A read-only program of a static ability's source and its controller, and
/// the register that holds its count (rule 613.4c).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct StaticContributionValue<P = ProgramId> {
    pub program: P,
    pub register: u16,
}

/// The number that the text of an activation states for its X (rule 107.3c).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct StatedX<P = ProgramId> {
    pub value: StaticContributionValue<P>,
    /// The number is a property of "the exiled card". With no such card X
    /// has no value, and several cards give their sum (rule 607.3).
    pub of_exiled_card: bool,
}

/// One public value domain chosen before a permanent enters.
pub use vizier_rules::{EntryValueKind, ListedTypes, NameRestriction};

/// How the positive card types of a static selector combine (CR 205.2b).
/// Excluded types always disqualify the object individually.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum StaticTypeMatch {
    #[default]
    Any,
    All,
}

impl StaticSelectorDefinition {
    /// The caller handles unrestricted selectors and source-only relations.
    #[must_use]
    pub fn matches_permanent_types(&self, actual: &[CardTypeId]) -> bool {
        let mut required = self.permanent_types.iter();
        match self.type_match {
            StaticTypeMatch::Any => required.any(|kind| actual.contains(kind)),
            StaticTypeMatch::All => {
                !self.permanent_types.is_empty() && required.all(|kind| actual.contains(kind))
            }
        }
    }

    #[must_use]
    pub fn valid_type_match(&self) -> bool {
        match self.type_match {
            StaticTypeMatch::Any => true,
            StaticTypeMatch::All => {
                self.permanent_types.len() >= 2
                    && self
                        .permanent_types
                        .windows(2)
                        .all(|pair| pair[0].index() < pair[1].index())
            }
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum StaticObjectFilter {
    AnyCounter,
    Counter(crate::CounterKind),
    Modified,
    HasKeyword(crate::GrantedKeyword),
    /// Any instance of toxic, independent of its numeric value (rule 702.164).
    HasToxic,
    /// The attacker's current defender is the player last chosen by this source.
    AttackingLastChosenPlayer,
    /// A settled state or a later fact admitted only for its rule reader.
    State(vizier_rules::ObjectStateFact),
}

/// State filters take the tags below this base, past every keyword tag.
const STATE_FILTER_TAG: i64 = -1000;

impl StaticObjectFilter {
    // Positive tags retain the existing named counter encoding and hash.
    // Nonpositive tags distinguish the other live object predicates.
    #[must_use]
    pub const fn runtime_tag(self) -> i64 {
        match self {
            Self::AnyCounter => 0,
            Self::Counter(kind) => kind.runtime_tag(),
            Self::Modified => -1,
            Self::HasKeyword(keyword) => -1 - keyword.runtime_tag(),
            Self::HasToxic => -900,
            Self::AttackingLastChosenPlayer => -902,
            Self::State(fact) => STATE_FILTER_TAG - fact.tag() as i64,
        }
    }

    #[must_use]
    pub fn from_runtime_tag(tag: i64) -> Option<Self> {
        match tag {
            0 => Some(Self::AnyCounter),
            -1 => Some(Self::Modified),
            -900 => Some(Self::HasToxic),
            -902 => Some(Self::AttackingLastChosenPlayer),
            ..STATE_FILTER_TAG => u8::try_from(STATE_FILTER_TAG - tag)
                .ok()
                .and_then(vizier_rules::ObjectStateFact::from_tag)
                // Admission checks the reader of each post-layer state.
                .filter(|fact| {
                    fact.settled()
                        || matches!(
                            fact,
                            vizier_rules::ObjectStateFact::PowerBelowToughness
                                | vizier_rules::ObjectStateFact::PowerEqualsToughness
                                | vizier_rules::ObjectStateFact::PowerAboveBase
                                | vizier_rules::ObjectStateFact::PowerDiffersFromBase
                                | vizier_rules::ObjectStateFact::NoAbilities
                                | vizier_rules::ObjectStateFact::Goaded
                        )
                })
                .map(Self::State),
            STATE_FILTER_TAG..=-2 => {
                crate::GrantedKeyword::from_runtime_tag(-1 - tag).map(Self::HasKeyword)
            }
            _ => crate::CounterKind::from_runtime_tag(tag).map(Self::Counter),
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct StaticSelectorDefinition {
    pub permanent_types: Vec<CardTypeId>,
    pub type_match: crate::StaticTypeMatch,
    pub excluded_permanent_types: Vec<CardTypeId>,
    pub subtypes: Vec<SubtypeId>,
    pub supertype: Option<SupertypeId>,
    pub color: Option<ManaColor>,
    pub color_negated: bool,
    pub controller: StaticControllerScope,
    pub tapped: Option<bool>,
    pub source_tapped: Option<bool>,
    /// Optional live condition on the selected object.
    pub object_filter: Option<StaticObjectFilter>,
    pub attacking: bool,
    pub blocking: bool,
    pub object_relation: StaticObjectRelation,
    /// The atoms of the affected set that the fields above do not state, as
    /// the shared object predicate. It holds beside them, and reads only
    /// facts that the layers before the contribution have settled (613.8).
    pub predicate: Option<Box<SelectionPredicateDefinition>>,
}

#[path = "model_ability_programs.rs"]
mod ability_programs;
pub use ability_programs::{
    AbilityLink, AbilityLinkRole, AbilityPrograms, AwakenDefinition, CREATED_NEXT_LINK_ROLE,
    CREATED_WATCH_LINK_ROLE, CastingBranch, CleaveDefinition, DELAYED_FOLLOWUP_LINK_ROLE,
    EntwineDefinition, GRANTED_SPELL_LINK_ROLE, MANA_SPENT_LINK_ROLE, ModeChoiceDefinition,
    ModeChooser, ModeCountCondition, ModeCountTest, ModeDefinition, ModeHistory,
    PLAY_RIDER_LINK_ROLE, REFLEXIVE_LINK_ROLE, SECOND_CREATED_NEXT_LINK_ROLE,
    SECOND_CREATED_WATCH_LINK_ROLE,
};

#[path = "model_mana.rs"]
mod mana;
pub use mana::{ColorSet, ColorSetError, ManaColor, ManaCostExpr, ManaKind, ManaSymbol};

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TypeLine {
    pub supertypes: crate::TypeList<SupertypeId>,
    pub card_types: crate::TypeList<CardTypeId>,
    pub subtypes: crate::TypeList<SubtypeId>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum CardDeckRestriction {
    RequiresAnte,
    /// Deck-construction exception to the legendary-creature commander rule
    /// (CR 903.3a). This permission does not designate an in-game object.
    CanBeCommander,
    /// CR 113.6n / 100.2a: this printed name is exempt from copy limits.
    UnlimitedCopies,
    /// A partner ability: which pair of commanders the card can join
    /// (CR 702.124).
    Partner(PartnerAbility),
    /// A second commander that this card allows by character.
    CommanderPair(crate::CommanderPairing),
    /// A permission of the deck that this card commands (CR 903.5).
    CommanderDeck(crate::CommanderAllowance),
    /// "A deck can have up to N cards named NAME."
    CopyLimit(u8),
    /// The lit numbers that one printing of this Attraction shows, as bits
    /// one to six (rule 717.1). A card in an Attraction deck shows one set of
    /// its definition.
    AttractionLights(u8),
}

/// The form of a partner ability. Different forms cannot be combined
/// (CR 702.124f).
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum PartnerAbility {
    /// "Partner" (CR 702.124h).
    Partner,
    /// "Partner—Character select" (CR 702.124i).
    CharacterSelect,
    /// "Partner—Father & son" (CR 702.124i).
    FatherAndSon,
    /// "Partner—Friends forever" (CR 702.124i).
    FriendsForever,
    /// "Partner—Survivors" (CR 702.124i).
    Survivors,
    /// "Partner with [name]" (CR 702.124j).
    With(CardNameId),
    /// "Choose a Background" (CR 702.124k).
    ChooseBackground,
    /// "Doctor's companion" (CR 702.124m).
    DoctorsCompanion,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CardDefinition {
    pub id: CardDefId,
    pub oracle_id: String,
    pub local_id: Option<crate::LocalCardId>,
    pub original_set_codes: Vec<crate::ExpansionCode>,
    pub name: CardNameId,
    pub layout: Layout,
    pub faces: Vec<FaceDefId>,
    pub default_face: FaceDefId,
    pub color_identity: ColorSet,
    pub color_identity_is_explicit: bool,
    pub produced_mana: Option<Vec<ManaKind>>,
    pub components: Vec<ComponentDefId>,
    pub printing: PrintingId,
    pub keywords: Vec<KeywordAbilityId>,
    pub deck_restrictions: BTreeSet<CardDeckRestriction>,
    pub casting_restrictions: BTreeSet<CardCastingRestriction>,
}

/// Cards discarded in addition to the other costs of a graveyard cast.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[repr(u8)]
pub enum GraveyardDiscard {
    One = 1,
    Two = 2,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FaceDefinition {
    pub id: FaceDefId,
    pub card: CardDefId,
    pub oracle_id: Option<String>,
    pub name: CardNameId,
    pub mana_cost: CostExprId,
    /// Optional additional mana paid as this face is cast (CR 702.33).
    pub kicker_cost: Option<crate::KickerCost<CostExprId>>,
    /// Payment components of a kicker cost beside its mana, paid when the
    /// spell is kicked (CR 702.33a).
    pub kicker_additional_costs: Vec<AdditionalCostDefinition>,
    /// Printed gift; its opponent is chosen separately during announcement.
    pub gift: Option<GiftKind>,
    /// Bestow alternative cost: this face may be cast as an Aura with enchant creature.
    pub bestow_cost: Option<CostExprId>,
    /// Optional casting cost whose payment returns a resolving spell to hand.
    pub buyback: Option<BuybackDefinition>,
    /// Alternative mana cost permitting this card to be cast from its owner's graveyard.
    pub evoke_cost: Option<CostExprId>,
    pub evoke_additional_costs: Vec<AdditionalCostDefinition>,
    /// Sneak alternative mana cost during the caster's declare blockers step.
    pub sneak_cost: Option<CostExprId>,
    pub flashback_cost: Option<CostExprId>,
    /// The parts of the flashback cost that are not mana. The caster pays
    /// them with the mana, as one cost (rules 702.34a and 118.9).
    pub flashback_additional_costs: Vec<AdditionalCostDefinition>,
    /// CR 702.180: graveyard alternative cost reduced by one optionally tapped creature.
    pub harmonize_cost: Option<CostExprId>,
    /// CR 702.187: permission after discarding this incarnation this turn.
    pub mayhem: Option<MayhemDefinition>,
    /// CR 702.173: optional cost after qualifying combat damage this turn.
    pub freerunning_cost: Option<CostExprId>,
    /// Other parts of the alternative payment, due only when elected.
    pub freerunning_additional_costs: Vec<AdditionalCostDefinition>,
    /// CR 702.76: alternative cost unlocked by shared creature-type combat damage.
    pub prowl_cost: Option<CostExprId>,
    pub spectacle_cost: Option<CostExprId>,
    /// Printed clause position, retained without reading Oracle text at runtime.
    pub freerunning_ordinal: Option<u32>,
    pub prowl_ordinal: Option<u32>,
    pub spectacle_ordinal: Option<u32>,
    /// Disturb mana cost on the front face of a transforming card (CR 702.146).
    pub disturb_cost: Option<CostExprId>,
    /// More Than Meets the Eye alternative cost on a transforming front face.
    pub converted_cast_cost: Option<CostExprId>,
    /// Source clause position of the converted-casting permission.
    pub converted_cast_ordinal: Option<u32>,
    /// Escape alternative cost and its other-card exile payment (CR 702.138).
    pub escape: Option<EscapeDefinition>,
    /// Suspend's time-counter count and mana paid to exile this card from hand.
    pub suspend: Option<SuspendDefinition>,
    /// Alternative mana cost offered when this card is discarded into exile.
    pub madness_cost: Option<CostExprId>,
    /// Alternative cost offered by the linked first-draw reveal trigger (CR 702.94).
    pub miracle_cost: Option<CostExprId>,
    /// Permission to cast this face from its owner's graveyard by discarding cards.
    pub graveyard_discard_permission: Option<GraveyardDiscard>,
    /// Alternative cost for a mutating creature spell (CR 702.140).
    pub mutate: Option<crate::MutateDefinition>,
    /// Each printed splice ability offers its own additional cost and host qualification.
    pub splice: Vec<crate::SpliceDefinition>,
    pub colors: ColorSet,
    pub colors_are_explicit: bool,
    pub color_indicator: Option<ColorSet>,
    pub produced_mana: Option<Vec<ManaKind>>,
    pub type_line: TypeLine,
    pub power: Option<NumberExpr>,
    pub toughness: Option<NumberExpr>,
    pub loyalty: Option<NumberExpr>,
    pub defense: Option<NumberExpr>,
    pub abilities: Vec<AbilityDefId>,
    pub keywords: Vec<KeywordAbilityId>,
    /// Oracle clause ordinals aligned with `keywords`; `u32::MAX` means the
    /// source keyword had no standalone clause to locate.
    /// An empty vector on a face with keywords means no source position metadata
    /// was supplied, as in packs compiled before the opt-in catalog extension.
    pub keyword_ordinals: Vec<u32>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MayhemDefinition {
    /// None means costless Mayhem: play using the ordinary cost and timing.
    pub cost: Option<CostExprId>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct EscapeDefinition {
    pub cost: CostExprId,
    pub exile_count: u16,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct BuybackDefinition {
    pub mana_cost: CostExprId,
    pub additional_costs: Vec<AdditionalCostDefinition>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct SuspendDefinition {
    /// The printed count, which is at least one. Zero stands for "Suspend X".
    pub time_counters: u32,
    pub cost: CostExprId,
}

impl SuspendDefinition {
    /// The action announces X, which its cost pays and which is the number
    /// of time counters (rule 702.62a).
    #[must_use]
    pub fn announces_x(self) -> bool {
        self.time_counters == 0
    }
}

/// Definition that owns an ability template, independent of runtime control.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum AbilityOwner {
    Face(FaceDefId),
    Token(TokenDefId),
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AbilityDefinition {
    // Sparse stages are boxed: most abilities use none of them, and inline
    // storage made every catalog row pay for all of them (hosted heap budget).
    pub id: AbilityDefId,
    pub owner: AbilityOwner,
    pub ordinal: u32,
    pub kind: AbilityKind,
    pub active_zones: ZonePredicate,
    pub activation: Option<Box<ActivationDefinition>>,
    pub additional_costs: Vec<AdditionalCostDefinition>,
    pub target_count_cost_increase: Option<TargetCountCostIncreaseDefinition>,
    pub variable_mana_requirement: Option<crate::ManaKindSet>,
    /// Caps life this ability gains from its own damage at the mana of this
    /// kind spent on the variable cost. Requires a variable mana requirement
    /// that admits the kind.
    pub variable_mana_life_gain_bound: Option<crate::ManaKind>,
    pub variable_maximum: Option<crate::VariableMaximum>,
    pub trigger: Option<Box<TriggerDefinition>>,
    /// The rule of a static ability about how often abilities trigger.
    pub trigger_rule: Option<Box<crate::TriggerRuleDefinition>>,
    /// Ordered choice/payment staging performed while this ability resolves.
    ///
    /// These stages belong to the resolving ability rather than to the event
    /// that created it, so spells and activated abilities can use the same
    /// contracts as triggered abilities.
    pub resolution_payment: Option<Box<ResolutionPaymentDefinition>>,
    pub resolution_sacrifice: Option<Box<ResolutionSacrificeDefinition>>,
    pub resolution_object_choice: Option<Box<ResolutionObjectChoiceDefinition>>,
    pub resolution_number_choice: Option<Box<ResolutionNumberChoiceDefinition>>,
    pub resolution_subgame: Option<ResolutionSubgameDefinition>,
    /// Objects locked when an activated ability is created and followed across
    /// zone changes through the stack ability's existing typed captures.
    pub resolution_objects: Vec<ResolutionObjectDefinition>,
    /// Restrictions carried by mana emitted while this ability resolves.
    /// This ability-level contract composes across spells, activated
    /// abilities, and triggered abilities.
    pub resolution_mana_spend_restrictions: Vec<ManaSpendRestrictionDefinition>,
    pub static_contributions: Vec<StaticContribution>,
    pub targets: Vec<TargetGroupDefinition>,
    pub mode_choice: Option<Box<ModeChoiceDefinition>>,
    pub traits: BTreeSet<AbilityTrait>,
    pub captures: Vec<CaptureSpec>,
    pub link: Option<AbilityLink>,
    pub token_definitions: Vec<TokenDefId>,
    /// The verified command-zone template used by this ability's `EmblemCreation` action.
    pub emblem_definition: Option<CardDefId>,
    /// The verified printed definition named by this ability's Conjure action.
    pub named_conjure_definitions: Vec<CardDefId>,
    pub mechanic: MechanicId,
    pub programs: AbilityPrograms,
    /// Rules text written at pack build. Excluded from the catalog hash.
    /// Without one, the renderer decodes the definition's programs.
    pub display: Option<Box<crate::DisplayTemplate>>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TokenDefinition {
    /// The back-face definition of a transforming token.
    pub transform_into: Option<TokenDefId>,
    pub id: TokenDefId,
    pub name: CardNameId,
    pub mana_cost: CostExprId,
    pub colors: ColorSet,
    /// Printed order of token colors, retained for rules-text round trips.
    /// An empty list uses the canonical color-set order for older artifacts.
    pub printed_colors: Vec<ManaColor>,
    pub type_line: TypeLine,
    pub power: Option<NumberExpr>,
    pub toughness: Option<NumberExpr>,
    /// The starting loyalty that the creating effect states (rules 111.3 and
    /// 306.5b). A token with none enters with no loyalty counters.
    pub loyalty: Option<NumberExpr>,
    pub abilities: Vec<AbilityDefId>,
    pub keywords: Vec<KeywordAbilityId>,
    /// Preserves whether printed token abilities were introduced as a
    /// separate sentence rather than an inline characteristic clause.
    pub abilities_as_sentence: bool,
    /// Preserves the token self-reference wording used in its printed
    /// ability bodies.
    pub self_reference_is_creature: bool,
    /// Exceptions to the copiable values of a token copy (707.9). Each
    /// takes its values from the field of this definition that it names.
    pub copy_changes: Vec<crate::token_copy_program::CopyChange>,
}

impl AbilityDefinition {
    /// Whether the branch choice belongs to resolution of an activated ability.
    #[must_use]
    pub fn chooses_modes_on_resolution(&self) -> bool {
        self.traits.contains(&AbilityTrait::ChooseModesOnResolution)
    }

    /// The mode menu used before locking activation or casting costs.
    #[must_use]
    pub fn announcement_mode_choice(&self) -> Option<&ModeChoiceDefinition> {
        self.mode_choice
            .as_deref()
            .filter(|_| !self.chooses_modes_on_resolution())
    }

    #[must_use]
    pub fn primary_program(&self) -> Option<ProgramId> {
        self.programs
            .resolution
            .or(self.programs.cost)
            .or(self.programs.replacement)
            .or_else(|| self.programs.continuous.first().copied())
            // The rule that replaces an event is the primary program. Its
            // body is never found alone.
            .or(self.programs.event_body)
            // A condition only qualifies the ability's other program.
            .or(self.programs.condition)
    }

    /// A source-counter payment that is paid while announcing a mana ability.
    ///
    /// Source-counter payments otherwise describe an optional payment made
    /// while a resolving object is on the stack. This exact, typed shape is a
    /// cost instead: its number choice is made with the activation and the
    /// counters are removed before the mana is produced.
    #[must_use]
    pub fn activation_time_source_counter_payment(&self) -> Option<(CounterKind, u16)> {
        let activation = self.activation.as_ref()?;
        if self.kind != AbilityKind::Activated
            || !activation.is_mana_ability
            || activation.mana_cost.is_none()
            || activation.source_disposition != ActivationSourceDisposition::None
            || activation.source_counter_cost.is_some()
            || !self.additional_costs.is_empty()
            || !self.targets.is_empty()
            || self.resolution_sacrifice.is_some()
            || self.resolution_object_choice.is_some()
            || !self.resolution_objects.is_empty()
            || self.resolution_subgame.is_some()
            || self.mode_choice.is_some()
        {
            return None;
        }
        let payment = self.resolution_payment.as_ref()?;
        let ResolutionPaymentCost::SourceCounters { counter, amount } = &payment.cost else {
            return None;
        };
        let ResolutionNumberExpression::ResolutionVariable { variable } = amount else {
            return None;
        };
        if payment.payer != TriggerPlayer::AbilityController
            || payment.effect_on != ResolutionPaymentOutcome::Paid
            || payment.preparation_program.is_some()
            || payment.alternate_program.is_some()
        {
            return None;
        }
        let choice = self.resolution_number_choice.as_ref()?;
        (*variable == 0
            && choice.variable == *variable
            && choice.minimum == ResolutionNumberExpression::Constant(0)
            && choice.maximum
                == ResolutionNumberExpression::SourceCounterCount { counter: *counter })
        .then_some((*counter, *variable))
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ComponentDefinition {
    pub id: ComponentDefId,
    pub card: CardDefId,
    pub external_id: String,
    pub kind: crate::ComponentKind,
    pub name: CardNameId,
    pub type_line: String,
    pub source_uri: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PrintingDefinition {
    pub id: PrintingId,
    pub card: CardDefId,
    pub source_schema_version: u32,
    pub printing_id: Option<String>,
    pub set_code: Option<String>,
    pub collector_number: Option<String>,
    pub games: Vec<String>,
    pub source_uri: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RegistryEntry {
    pub external_id: String,
    pub schema_version: u32,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SemanticRegistry<K> {
    pub(crate) storage: std::sync::Arc<crate::registry_storage::RegistryStorage<K>>,
    pub(crate) marker: PhantomData<fn() -> K>,
}

impl<K> SemanticRegistry<K> {
    #[doc(hidden)]
    pub fn from_ruleset(
        ruleset: &Ruleset,
        namespace: SemanticNamespace,
        required: &BTreeSet<String>,
    ) -> Result<Self, CatalogError> {
        if required
            .iter()
            .any(|name| ruleset.semantic(namespace, name).is_none())
        {
            return Err(CatalogError::MissingSemantic);
        }
        let names = ruleset
            .semantics()
            .iter()
            .filter(|entry| entry.namespace == namespace)
            .map(|entry| entry.external_id.clone())
            .collect::<Vec<_>>();
        let mut entries = Vec::with_capacity(names.len());
        let mut by_external_id = BTreeMap::new();
        for name in names {
            let index = u32::try_from(entries.len()).map_err(|_| CatalogError::Capacity)?;
            let id = DenseId::from_index(index);
            entries.push(RegistryEntry {
                external_id: name.clone(),
                schema_version: 1,
            });
            by_external_id.insert(name, id);
        }
        Ok(Self {
            storage: std::sync::Arc::new(crate::registry_storage::RegistryStorage::new(
                entries,
                by_external_id,
            )),
            marker: PhantomData,
        })
    }

    #[must_use]
    pub fn get(&self, id: DenseId<K>) -> Option<&RegistryEntry> {
        self.storage.entries.get(usize::try_from(id.index()).ok()?)
    }

    #[must_use]
    pub fn id_for(&self, external_id: &str) -> Option<DenseId<K>> {
        self.storage.by_external_id.get(external_id).copied()
    }

    #[must_use]
    pub fn entries(&self) -> &[RegistryEntry] {
        &self.storage.entries
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SemanticRegistries {
    pub supertypes: SemanticRegistry<SupertypeKey>,
    pub card_types: SemanticRegistry<CardTypeKey>,
    pub subtypes: SemanticRegistry<SubtypeKey>,
    pub keywords: SemanticRegistry<KeywordAbilityKey>,
    pub mechanics: SemanticRegistry<MechanicKey>,
    pub card_names: SemanticRegistry<CardNameKey>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DefinitionCatalog {
    pub(crate) hash_cache: crate::catalog_hash_cache::CatalogHashCache,
    pub dungeons: BTreeMap<CardDefId, crate::dungeon::DungeonDefinition>,
    pub cards: crate::CatalogTable<CardDefinition>,
    pub faces: crate::CatalogTable<FaceDefinition>,
    pub abilities: crate::CatalogTable<AbilityDefinition>,
    pub tokens: crate::CatalogTable<TokenDefinition>,
    pub costs: crate::CatalogTable<ManaCostExpr>,
    pub programs: crate::ProgramTable,
    pub components: crate::CatalogTable<ComponentDefinition>,
    pub printings: crate::CatalogTable<PrintingDefinition>,
    pub registries: SemanticRegistries,
    pub(crate) indexes: std::sync::Arc<crate::catalog_indexes::CatalogIndexes>,
    pub(crate) by_card_name_hash: std::sync::Arc<crate::registry_storage::NameIndex<CardNameKey>>,
    /// The table of the release for a catalog that holds a part of its faces.
    /// A whole catalog has none: its faces state the same facts.
    pub(crate) card_name_shapes: Option<crate::card_name_shapes::CardNameShapes>,
    pub(crate) meld_pairs: BTreeMap<CardDefId, crate::MeldPair>,
    pub(crate) specialize_families: BTreeMap<CardDefId, crate::SpecializeFamily>,
}

#[path = "catalog_assembler.rs"]
mod assembler;
pub use assembler::CatalogAssembler;
#[path = "catalog_row_ids.rs"]
mod row_ids;
pub use row_ids::{RowIds, RowTable};

impl DefinitionCatalog {
    /// Whether all definition indices coincide with physical row positions.
    #[must_use]
    pub fn has_dense_tables(&self) -> bool {
        self.cards.is_dense()
            && self.faces.is_dense()
            && self.abilities.is_dense()
            && self.tokens.is_dense()
            && self.costs.is_dense()
            && self.programs.is_dense()
            && self.components.is_dense()
            && self.printings.is_dense()
    }

    #[inline]
    #[must_use]
    pub fn card(&self, id: CardDefId) -> Option<&CardDefinition> {
        self.cards.get(usize::try_from(id.index()).ok()?)
    }

    #[inline]
    #[must_use]
    pub fn face(&self, id: FaceDefId) -> Option<&FaceDefinition> {
        self.faces.get(usize::try_from(id.index()).ok()?)
    }

    #[inline]
    #[must_use]
    pub fn ability(&self, id: AbilityDefId) -> Option<&AbilityDefinition> {
        self.abilities.get(usize::try_from(id.index()).ok()?)
    }

    #[inline]
    #[must_use]
    pub fn token(&self, id: TokenDefId) -> Option<&TokenDefinition> {
        self.tokens.get(usize::try_from(id.index()).ok()?)
    }

    #[inline]
    #[must_use]
    pub fn cost(&self, id: CostExprId) -> Option<&ManaCostExpr> {
        self.costs.get(usize::try_from(id.index()).ok()?)
    }

    #[inline]
    #[must_use]
    pub fn program(&self, id: ProgramId) -> Option<&Program> {
        self.programs.get(usize::try_from(id.index()).ok()?)
    }

    #[inline]
    #[must_use]
    pub fn component(&self, id: ComponentDefId) -> Option<&ComponentDefinition> {
        self.components.get(usize::try_from(id.index()).ok()?)
    }

    #[must_use]
    pub fn printing(&self, id: PrintingId) -> Option<&PrintingDefinition> {
        self.printings.get(usize::try_from(id.index()).ok()?)
    }

    #[must_use]
    pub fn id_for_oracle(&self, oracle_id: &str) -> Option<CardDefId> {
        self.indexes.id_for_oracle(oracle_id)
    }

    #[must_use]
    pub fn id_for_local(&self, local_id: &crate::LocalCardId) -> Option<CardDefId> {
        self.cards
            .iter()
            .find(|card| card.local_id.as_ref() == Some(local_id))
            .map(|card| card.id)
    }

    #[must_use]
    pub fn face_mana_value(&self, face: FaceDefId, chosen_x: i64) -> Option<i64> {
        let face = self.face(face)?;
        // The back face of a transforming card, as a spell or a permanent,
        // has the value of the front face (rule 202.3b). A copy of it does
        // not ask here.
        let front = self
            .card(face.card)
            .filter(|card| card.layout == Layout::Transform);
        let cost = match front {
            Some(card) => self.face(card.default_face)?.mana_cost,
            None => face.mana_cost,
        };
        self.cost_mana_value(cost, chosen_x)
    }
}

#[path = "model_indexes.rs"]
mod indexes;

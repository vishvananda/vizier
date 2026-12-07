//! Typed target descriptions shared by Oracle recognizers.
#[allow(
    clippy::wildcard_imports,
    reason = "target authoring types share their parent vocabulary"
)]
use super::*;

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum BoundedZoneCardTypes {
    Any,
    Permanent,
    Specific(Vec<PermanentType>),
}

impl BoundedZoneCardTypes {
    pub(crate) fn names(&self) -> Vec<&'static str> {
        match self {
            Self::Any => Vec::new(),
            Self::Permanent => vizier_content_magic::MAGIC_PERMANENT_CARD_TYPES.to_vec(),
            Self::Specific(types) => types.iter().map(|kind| kind.oracle_name()).collect(),
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TargetSpec {
    pub count_binding: TargetCountBinding,
    pub minimum: u16,
    pub maximum: u16,
    pub predicate: TargetSpecPredicate,
    pub distinct: bool,
    pub chooser: TargetChooser,
}

/// Extra operands for the cardinality of one announced target group.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TargetCountBinding {
    Fixed,
    ExactlyChosenX,
    UpToSourceCounters(crate::CounterKind),
}

/// Identifies who makes the choices for one target group.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TargetChooser {
    AbilityController,
    /// Repeat a controller-chosen group once for each opponent, bound to that player.
    AbilityControllerForEachOpponent,
    /// An opponent chooses the group; the ability controller chooses which
    /// opponent when more than one is available.
    OpponentChosenByAbilityController,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum TargetSpecCharacteristic {
    Power,
    Toughness,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum TargetSpecComparison {
    LessThan,
    LessThanOrEqual,
    Equal,
    GreaterThanOrEqual,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub struct TargetSpecCharacteristicComparison {
    pub target: TargetSpecCharacteristic,
    pub comparison: TargetSpecComparison,
    pub source: TargetSpecCharacteristic,
}
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum TargetSpecObjectRole {
    Spell,
    Permanent,
}
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum TargetSpecNumericValue {
    ManaValue,
    Power,
    Counter(crate::CounterKind),
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TargetSpecNumericComparison {
    pub role: TargetSpecObjectRole,
    pub required_types: Vec<PermanentType>,
    pub value: TargetSpecNumericValue,
    pub comparison: TargetSpecComparison,
    pub operand: NumberExpr,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum TargetSpecPredicate {
    SameController(Box<TargetSpecPredicate>),
    Any,
    Player,
    CreatureOrPlaneswalker,
    PlayerOrPlaneswalker,
    PlayerAttackedThisTurn,
    OpponentPlayer,
    OpponentPlayerOrPlaneswalker,
    Spell,
    Permanent,
    NonCommanderCreature,
    PermanentNotEnchanted,
    CreatureWithAttachedAura,
    FaceDownCreature,
    PermanentTypesOtherThanAttachedObject(Vec<PermanentType>),
    SpellWithSingleTarget,
    SpellNoncreature,
    SpellWithSingleTargetAtChosenXHalfManaValue,
    GiftConditionalSpellTypes(Vec<String>),
    OpponentPermanentTypes(Vec<PermanentType>),
    SpellCardTypes(Vec<String>),
    SpellCardTypesControlledBySourceController(Vec<String>),
    SpellSubtypes(Vec<String>),
    SpellTargetingSourceControllerPermanent {
        card_types: Vec<String>,
        subtypes: Vec<String>,
    },
    ActivatedOrTriggeredAbility,
    ActivatedAbilityFromSourceTypes(Vec<PermanentType>),
    PermanentTypes(Vec<PermanentType>),
    Historic,
    SnowLand,
    SpellType(PermanentType),
    SpellCharacteristics {
        required_types: Vec<PermanentType>,
        source_controller_only: bool,
        excluding_abilities_from_other_sources: Option<(PermanentType, String)>,
    },
    AttackingOrBlockingCreature,
    SpellCardTypesTargetingSourceControllerPermanent {
        card_types: Vec<String>,
        aura: bool,
    },
    BlockingCreature,
    BlockingCreatureControlledBy(TargetSpecControllerRelation),
    BlockedAttackingCreature,
    CreatureBlockedBySource,
    CreatureBlockingOrBlockedBySource,
    CreatureDealtDamageThisTurn,
    PermanentEnteredThisTurn {
        types: Vec<PermanentType>,
        tokens_only: bool,
    },
    DefendingPlayerCreature,
    AttackingSourceControllerCreature {
        excluded_keywords: Vec<GrantedKeyword>,
    },
    DefendingPlayerPermanentTypes(Vec<PermanentType>),
    TappedCreature,
    TappedCreatureControlledBy(TargetSpecControllerRelation),
    UntappedCreatureControlledBy(TargetSpecControllerRelation),
    CreaturePowerAtMost(i64),
    CreaturePowerToughness {
        power: i64,
        toughness: i64,
    },
    CreatureToughnessAtMost {
        maximum: i64,
        controller: TargetSpecControllerRelation,
    },
    PermanentColor(ManaColor),
    PermanentColors(Vec<ManaColor>),
    PermanentTypeColors {
        card_types: Vec<PermanentType>,
        colors: Vec<ManaColor>,
    },
    PermanentSubtype(String),
    PermanentSubtypes(Vec<String>),
    PermanentTypesOrSubtypes {
        card_types: Vec<PermanentType>,
        subtypes: Vec<String>,
    },
    PermanentWithoutSubtype(String),
    ActivePlayerContinuousCreatureWithoutSubtype(String),
    PermanentCharacteristics {
        required_types: Vec<PermanentType>,
        required_supertypes: Vec<String>,
        required_subtypes: Vec<String>,
        required_keywords: Vec<GrantedKeyword>,
        required_colors: Vec<ManaColor>,
        excluded_types: Vec<PermanentType>,
        excluded_colors: Vec<ManaColor>,
        excluded_supertypes: Vec<String>,
        excluded_subtypes: Vec<String>,
        excluded_keywords: Vec<GrantedKeyword>,
        controller: TargetSpecControllerRelation,
        owner: TargetSpecOwnerRelation,
        nontoken: bool,
        attacking: Option<bool>,
        exclude_source: bool,
        comparisons: Vec<TargetSpecCharacteristicComparison>,
    },
    WhiteEnchantmentWithoutCumulativeUpkeep,
    PermanentWithoutKeyword {
        required_types: Vec<PermanentType>,
        keyword: GrantedKeyword,
    },
    SourceControllerPermanentTypes(Vec<PermanentType>),
    PermanentAttachedToTypes {
        required_subtypes: Vec<String>,
        attached_to_types: Vec<PermanentType>,
    },
    PermanentTypesMatchingTarget {
        target_group: u16,
        matching_types: Vec<PermanentType>,
    },
    CreatureWithoutSharedTypesWithTarget {
        target_group: u16,
    },
    PermanentOtherThanTarget {
        target_group: u16,
    },
    PermanentTypesOtherThanTarget {
        target_group: u16,
        card_types: Vec<PermanentType>,
    },
    PermanentAttachedToTypesByController {
        required_subtypes: Vec<String>,
        attached_to_types: Vec<PermanentType>,
        controller: TargetSpecControllerRelation,
    },
    ObjectNumericComparison(TargetSpecNumericComparison),
    TeamworkConditionalManaValue {
        types: Vec<PermanentType>,
        maximum: i64,
    },
    SpellColor(ManaColor),
    SpellTargetingSource,
    SpellOrPermanent,
    SpellOrPermanentColor(ManaColor),
    SpellOrPermanentColorConditional(ManaColor),
    SpellOrCreatureColor(ManaColor),
    /// A card in the controller's library with the source's mana value (CR 702.53).
    SourceControllerLibraryCardWithSourceManaValue,
    SourceControllerGraveyardCreatureWithMutate,
    /// Named card types include nonpermanent types; lowers to the same zone-card predicate.
    SourceControllerZoneCardTypes {
        zone: AbilityZone,
        card_types: Vec<String>,
    },
    SourceControllerZoneCards {
        zone: AbilityZone,
        card_types: Vec<PermanentType>,
    },
    SourceControllerZoneCardsWithColors {
        zone: AbilityZone,
        card_types: Vec<PermanentType>,
        colors: Vec<ManaColor>,
    },
    SourceControllerZoneCreatureCardsWithAnySubtype {
        zone: AbilityZone,
        subtypes: Vec<String>,
    },
    SourceControllerZoneCardsWithAnySubtype {
        zone: AbilityZone,
        subtypes: Vec<String>,
    },
    SourceControllerZoneCardsWithTypesAndManaValue {
        zone: AbilityZone,
        card_types: Vec<PermanentType>,
        maximum_mana_value: u32,
    },
    SourceControllerZoneCardsWithSubtypesAndManaValue {
        zone: AbilityZone,
        card_types: BoundedZoneCardTypes,
        required_subtypes: Vec<String>,
        maximum_mana_value: u32,
    },
    ZoneCards {
        zone: AbilityZone,
        card_types: Vec<PermanentType>,
        required_supertypes: Vec<String>,
        required_subtypes: Vec<String>,
    },
    ZonePermanentCards {
        zone: AbilityZone,
        required_subtypes: Vec<String>,
    },
    TargetPlayerZoneCards {
        zone: AbilityZone,
        card_types: Vec<PermanentType>,
        player_target_group: u16,
    },
    CapturedCombatDamageGraveyardSpell,
    CapturedDamageRecipientCreature,
    AnteCard,
}

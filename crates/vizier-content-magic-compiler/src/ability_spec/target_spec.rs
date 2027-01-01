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
    /// The same for each player, the controller included.
    AbilityControllerForEachPlayer,
    /// An opponent chooses the group; the ability controller chooses which
    /// opponent when more than one is available.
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
    Toughness,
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

/// A value of the announcing ability that an input atom of a target's
/// object predicate reads.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum TargetSpecPredicateInput {
    /// The source of the announcing ability, including its generation.
    Source,
    /// The object that the departed source became (rule 400.7).
    SourceSuccessor,
    EventSuccessor,
    Controller,
    Subtype(String),
    /// The X that the ability announces.
    ChosenX,
    /// The count that a read-only program of the source and the controller
    /// leaves in a register.
    Counted(Box<vizier_content_magic::StaticContributionValue<vizier_rules::Program>>),
    /// The player of the event that the trigger observed.
    EventPlayer,
    /// The amount of the event that the trigger observed, which a count of
    /// targets or a bound of their predicate reads.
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
    /// The number of times the source was kicked, which a count of targets
    /// reads.
    SourceTimesKicked,
    /// A multiple of the announced X, which a count of targets reads.
    ScaledX {
        times: u8,
        plus: u8,
    },
}

impl TargetSpecPredicate {
    /// The read-only program that accepts a player, inside its wrappers.
    pub(crate) fn player_program(&self) -> Option<&vizier_rules::Program> {
        let mut predicate = self;
        loop {
            if let Self::UpToCount { inner, .. }
            | Self::Related { inner, .. }
            | Self::SameController(inner)
            | Self::SameOwner(inner) = predicate
            {
                predicate = inner;
            } else if let Self::PlayerHolding(program) = predicate {
                return Some(program);
            } else {
                return None;
            }
        }
    }

    /// The read-only programs that the predicate states, in the order of the
    /// catalog rows: its computed bounds, then its test of a player.
    pub(crate) fn read_programs(&self) -> impl Iterator<Item = &vizier_rules::Program> {
        self.computed_bounds()
            .map(|value| &value.program)
            .chain(self.player_program())
    }

    /// The computed bounds that the object predicate states, in order.
    pub(crate) fn computed_bounds(
        &self,
    ) -> impl Iterator<Item = &vizier_content_magic::StaticContributionValue<vizier_rules::Program>>
    {
        let mut predicate = self;
        let mut group_inputs = Vec::new();
        loop {
            match predicate {
                Self::UpToCount { count, inner } => {
                    group_inputs.push(count);
                    predicate = inner;
                }
                Self::Related { relation, inner } => {
                    group_inputs.extend(relation.input());
                    predicate = inner;
                }
                Self::SameController(inner) | Self::SameOwner(inner) => predicate = inner,
                _ => break,
            }
        }
        let inputs = if let Self::ObjectMatching { inputs, .. }
        | Self::KindsMatching { inputs, .. } = predicate
        {
            inputs.as_slice()
        } else if let Self::StackObject {
            matching: Some(matching),
            ..
        } = predicate
        {
            matching.inputs.as_slice()
        } else {
            &[]
        };
        group_inputs
            .into_iter()
            .chain(inputs)
            .filter_map(|input| match input {
                TargetSpecPredicateInput::Counted(value) => Some(value.as_ref()),
                TargetSpecPredicateInput::Source
                | TargetSpecPredicateInput::Controller
                | TargetSpecPredicateInput::Subtype(_)
                | TargetSpecPredicateInput::ChosenX
                | TargetSpecPredicateInput::EventPlayer
                | TargetSpecPredicateInput::SourceSuccessor
                | TargetSpecPredicateInput::EventSuccessor
                | TargetSpecPredicateInput::DefendingPlayer
                | TargetSpecPredicateInput::ActivePlayer
                | TargetSpecPredicateInput::EventObject(_)
                | TargetSpecPredicateInput::ControllerGraveyardSize
                | TargetSpecPredicateInput::SourceTimesKicked
                | TargetSpecPredicateInput::ScaledX { .. }
                | TargetSpecPredicateInput::EventAmount => None,
            })
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum TargetSpecPredicate {
    SameController(Box<TargetSpecPredicate>),
    SameOwner(Box<TargetSpecPredicate>),
    /// The chosen targets hold the relation.
    Related {
        relation: vizier_content_magic::TargetRelation<TargetSpecPredicateInput>,
        inner: Box<TargetSpecPredicate>,
    },
    /// The group holds at most the number that `count` reads.
    UpToCount {
        count: TargetSpecPredicateInput,
        inner: Box<TargetSpecPredicate>,
    },
    /// An object in a specified domain that satisfies the engine's predicate, lowered
    /// from an Oracle object filter.
    ObjectMatching {
        domain: vizier_content_magic::TargetObjectDomain,
        predicate: vizier_rules::ObjectPredicate,
        inputs: Vec<TargetSpecPredicateInput>,
    },
    /// One target over several kinds of object, each with its own predicate.
    KindsMatching {
        kinds: Vec<(
            vizier_content_magic::TargetObjectDomain,
            vizier_rules::ObjectPredicate,
        )>,
        inputs: Vec<TargetSpecPredicateInput>,
    },
    Any,
    Player,
    CreatureOrPlaneswalker,
    PlayerOrPlaneswalker,
    PlayerAttackedThisTurn,
    /// A player whom the read-only program accepts.
    PlayerHolding(Box<vizier_rules::Program>),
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
    /// A spell or an ability on the stack; see [`crate::StackObjectTarget`].
    StackObject {
        kinds: vizier_content_magic::StackKinds,
        spell_types: Vec<String>,
        sole: Option<vizier_content_magic::SoleTarget>,
        controller: Option<vizier_content_magic::StackController>,
        source_types: Vec<String>,
        /// What the shared object predicate says beyond the fields above.
        matching: Option<Box<crate::ability_spec::SelectionPredicateSpec>>,
    },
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
    SpellColors(Vec<ManaColor>),
    SpellTargetingSource,
    SpellOrPermanent,
    SpellOrPermanentColor(ManaColor),
    SpellOrPermanentColorConditional(ManaColor),
    SpellOrCreatureColor(ManaColor),
    /// A card in the controller's library with the source's mana value (CR 702.53).
    SourceControllerLibraryCardWithSourceManaValue,
    SourceControllerLibraryCreatureCardWithSourceManaValue,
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

impl TargetSpecPredicate {
    #[must_use]
    pub fn spell_color(color: ManaColor) -> Self {
        Self::SpellColors(vec![color])
    }
}

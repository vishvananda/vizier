use vizier_content_magic::{
    AbilityZone, BasicLandType, CharacteristicCount, GrantedKeyword, ManaColor, PermanentType,
    StaticControllerScope, TriggerPlayer,
};

use crate::{
    ActivationSpec, AdditionalCostSpec, EffectDuration, EffectSpec, SpellEffectSpec, TargetSpec,
    TargetSpecPredicate, TriggerSpec,
};

/// Magic's vocabulary on the common authoring envelope. The public alias
/// preserves existing recognizers, structured inputs and pattern matches.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct MagicAbilityVocabulary;
impl vizier_content_text::AbilityVocabulary for MagicAbilityVocabulary {
    type Activation = ActivationSpec;
    type AdditionalCost = AdditionalCostSpec;
    type Target = TargetSpec;
    type ModeChoice = crate::ModeChoiceSpec;
    type Effect = EffectSpec;
    type Duration = EffectDuration;
    type Trigger = TriggerSpec;
    type Zone = AbilityZone;
    type Spell = SpellEffectSpec;
    type Condition = crate::EffectCondition;
    type Selector = StaticPermanentSelector;
}
pub type AbilityAst = vizier_content_text::AbilityAst<MagicAbilityVocabulary>;

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum TriggerEffect {
    GainLife {
        player: TriggerPlayer,
        amount: i64,
    },
    MayGainLife {
        player: TriggerPlayer,
        amount: i64,
    },
    LoseLife {
        player: TriggerPlayer,
        amount: i64,
    },
    DamagedPlayerLosesLifeFraction {
        divisor: u16,
        rounding: vizier_rules::IntegerDivisionRounding,
    },
    LoseLifeEqualToGraveyardCardTypeCount {
        player: TriggerPlayer,
        card_type: crate::PermanentType,
    },
    GainLifeEqualToCapturedDamage {
        player: TriggerPlayer,
    },
    /// Creates one token per damage captured by this trigger.
    CreateTokenEqualToCapturedDamage {
        player: TriggerPlayer,
        token: crate::TokenSpec,
    },
    /// Deals the observed damage amount back to a player the trigger captured.
    DealDamageEqualToCapturedDamage {
        player: TriggerPlayer,
    },
    /// Deals received damage to the current controller of an enchanted creature.
    DealDamageEqualToReceivedDamageToAttachedController,
    /// Deals the observed damage amount to the enchanted creature that dealt it.
    DealDamageEqualToCapturedDamageToAttachedObject,
    /// Deals the observed damage amount to the controller of the attached creature.
    DealDamageEqualToCapturedDamageToSubjectController,
    DealDamage {
        player: TriggerPlayer,
        amount: i64,
    },
    /// The source deals damage to the ability controller unless that player acquired the source this turn.
    DealDamageUnlessSourceAcquiredThisTurn {
        amount: i64,
    },
    /// The attached object deals fixed damage to its own owner.
    AttachedObjectDealsDamageToOwner {
        amount: i64,
    },
    /// Deals damage to each opponent and planeswalker this source damaged
    /// earlier in the game.
    DealDamageToHistoricalRecipients {
        amount: i64,
    },
    AddManaUntilEndOfPhase {
        color: ManaColor,
        amount: crate::ManaAmount,
    },
    AddManaUntilEndOfTurn {
        color: ManaColor,
        amount: crate::ManaAmount,
    },
    AddMana {
        player: TriggerPlayer,
        color: ManaColor,
        amount: u32,
    },
    AddManaOfProducedKind {
        player: TriggerPlayer,
        amount: u32,
    },
    AddManaOfSourceChosenColor {
        player: TriggerPlayer,
        amount: u32,
    },
    /// Lets the ability controller choose one color for mana that persists
    /// through steps and phases until the end of the turn.
    AddManaChoosingColorUntilEndOfTurn {
        player: TriggerPlayer,
        amount: u32,
    },
    /// Offers the controller of a tapped land extra mana, using a captured
    /// activation object to choose the snow-land amount.
    MayAddManaForSnowLand {
        color: ManaColor,
        normal_amount: u32,
        snow_amount: u32,
    },
    DealDamageEqualToControlledBasicLands {
        player: TriggerPlayer,
        land_type: BasicLandType,
    },
    DealDamageEqualToControlledSnowLands {
        player: TriggerPlayer,
    },
    DealDamageEqualToActivePlayerCharacteristicCount {
        selector: CharacteristicCount,
    },
    DealDamageEqualToUntappedLandsAtTurnStart {
        player: TriggerPlayer,
    },
    PlayerChangeByHandSize {
        player: TriggerPlayer,
        proposal: vizier_rules::ProposalKind,
        difference: HandSizeDifference,
    },
    DamageSubjectControllerEqualToToughness,
    GainLifeAndDrawEqualToSubjectToughness,
    PutPlusOneCounterOnSource,
    PutCounterOnSubject {
        counter: crate::CounterKind,
        amount: u32,
    },
    DoubleSubjectControllerLife,
    PutCounterOnPlayer {
        counter: crate::CounterKind,
        amount: u32,
    },
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum HandSizeDifference {
    HandSizeMinus(i64),
    ConstantMinusHandSize(i64),
}

#[derive(Debug, Clone, PartialEq, Eq)]
#[allow(
    clippy::large_enum_variant,
    reason = "typed target predicates are intentionally stored inline in compiler action models"
)]
pub enum SetTappedRecipient {
    Source,
    AttachedObject,
    Target(TargetSpecPredicate),
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct StaticPermanentSelector {
    pub permanent_types: Vec<PermanentType>,
    pub type_match: crate::StaticTypeMatch,
    pub excluded_permanent_types: Vec<PermanentType>,
    pub subtypes: Vec<String>,
    pub supertype: Option<crate::Supertype>,
    pub color: Option<ManaColor>,
    pub color_negated: bool,
    pub controller: StaticControllerScope,
    pub tapped: Option<bool>,
    pub source_tapped: Option<bool>,
    /// Optional live condition on the selected object.
    pub object_filter: Option<vizier_content_magic::StaticObjectFilter>,
    pub attacking: bool,
    pub blocking: bool,
    pub object_relation: crate::StaticObjectRelation,
    /// The atoms of the affected set that the fields above do not state, as
    /// the shared object predicate, which holds beside them.
    pub predicate: Option<Box<crate::ability_spec::SelectionPredicateSpec>>,
}

impl StaticPermanentSelector {
    #[must_use]
    pub const fn attached_to_source(&self) -> bool {
        matches!(
            self.object_relation,
            crate::StaticObjectRelation::AttachedToSource
        )
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TokenEntryMode {
    Standard,
    Tapped,
    TappedAttacking,
}

#[derive(Debug, Clone, PartialEq, Eq)]
#[expect(
    clippy::struct_excessive_bools,
    reason = "each field is one printed property"
)]
pub struct TokenSpec {
    /// The back face of a transforming token.
    pub transform_into: Option<Box<TokenSpec>>,
    /// Creation instruction puts these tokens onto the battlefield attacking.
    pub entry_mode: TokenEntryMode,
    pub name: String,
    /// A printed mana cost on a defined token, when its reminder provides one.
    pub mana_cost: Option<crate::ManaCostExpr>,
    /// The token's characteristics are copied from the target at creation.
    /// The remaining fields provide the typed token definition used as its
    /// substrate before the runtime copy state is established.
    pub copy_target: bool,
    pub colors: Vec<ManaColor>,
    pub supertypes: Vec<String>,
    pub permanent_types: Vec<PermanentType>,
    pub subtypes: Vec<String>,
    pub power: i64,
    pub toughness: i64,
    /// The starting loyalty that the creating effect states (rules 111.3 and
    /// 306.5b). A planeswalker token with none enters with no counters.
    pub loyalty: Option<i64>,
    pub keywords: Vec<GrantedKeyword>,
    pub abilities: Vec<crate::AbilityAst>,
    /// The evidence hash of each ability that node lowering compiled, keyed
    /// by token ability ordinal. The declaration of such an ability holds no
    /// behavior, so this keeps two definitions apart.
    pub ability_identities: std::collections::BTreeMap<usize, vizier_core::Hash256>,
    /// Whether the printed token abilities followed a separate "It has"
    /// sentence instead of an inline "with" clause.
    pub abilities_as_sentence: bool,
    /// Whether the token's printed ability bodies refer to it as a creature
    /// rather than as a token.
    pub self_reference_is_creature: bool,
    /// Exceptions to the copiable values of a token copy (707.9). Each
    /// takes its values from the field of this definition that it names.
    pub copy_changes: Vec<vizier_content_magic::token_copy_program::CopyChange>,
    /// Whether the creating instruction gives the power and the toughness,
    /// in that order. A given value replaces the printed number (111.3).
    pub size_at_creation: [bool; 2],
    /// The instruction gives only a name, which means the card of that name
    /// (rule 111.11). The linker takes every characteristic and ability of
    /// the definition from that card; the other fields here are empty.
    pub named_card: bool,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum PermanentSelector {
    CardTypes(Vec<PermanentType>),
    CardTypesAtMostManaValue(Vec<PermanentType>, u32),
    CardTypesWithoutColor(Vec<PermanentType>, ManaColor),
    BasicLandTypes(Vec<BasicLandType>),
}

pub use vizier_content_magic::mass_damage_program::{KeywordConstraint, MassDamageSelector};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ZoneMoveDestination {
    OwnerHand,
    SharedRegion {
        region: vizier_rules::RegionKind,
        placement: ZoneMovePlacement,
    },
    OwnerRegion {
        region: vizier_rules::RegionKind,
        placement: ZoneMovePlacement,
    },
    SourceControllerBattlefield,
    SourceControllerBattlefieldTapped,
    OwnerBattlefieldTapped,
    PlayerRegion {
        region: vizier_rules::RegionKind,
        player: crate::EffectPlayer,
        placement: ZoneMovePlacement,
    },
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ZoneMovePlacement {
    Top,
    Bottom,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ResolutionObjectOwnerSpec {
    AbilityController,
    ResolutionObjectOwner(u16),
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum MoveTargetSelector {
    BattlefieldPermanentTypes(Vec<PermanentType>),
    SourceControllerGraveyardCards { card_types: Vec<PermanentType> },
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CreatureTarget {
    Any,
    Blocking,
    Tapped,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum DestroyTargetSelector {
    Creature(CreatureTarget),
    PermanentTypes(Vec<PermanentType>),
    PermanentColor(ManaColor),
    PermanentSubtype(String),
    PermanentCharacteristics {
        required_types: Vec<PermanentType>,
        excluded_types: Vec<PermanentType>,
        excluded_colors: Vec<ManaColor>,
    },
}

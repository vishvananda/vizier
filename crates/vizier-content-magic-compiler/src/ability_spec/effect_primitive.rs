use super::{
    DamagePreventionAmount, DamagePreventionRider, DamagePreventionSubject,
    DamageReplacementAmount, DamageReplacementOutcome, DamageSourceSpec, EffectRecipient,
    NumberExpr, PreventedDamageKind,
};

/// Magic owns recipient, predicate, rider and numeric vocabularies. The shared
/// effect envelope does not change their admission or canonical hash encoding.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MagicEffectVocabulary;

/// Preserve the existing activator/controller distinction and name player targets.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ResourceRecipient {
    ActivatingPlayer,
    AbilityController,
    ActivePlayer,
    TargetPlayer,
}

impl vizier_content_text::effect::EffectVocabulary for MagicEffectVocabulary {
    type CountedRevealReward = crate::compiler_parley::RevealReward;
    type Voting = crate::compiler_voting::VotingSpec;
    type ResourcePaymentKind = vizier_rules::ResourcePaymentKind;
    type ResourceKindSource = crate::ManaKindSource;
    type ResourceKind = crate::ManaColor;
    type ResourceRecipient = ResourceRecipient;
    type ResourceCount = crate::ResolutionNumberExpression;
    type ResourceValidation = bool;
    type CreationTrigger = crate::compiler_collect_evidence::ReflexiveSpec;
    type CreationToken = crate::TokenSpec;
    type StoredIntegerRecipient = EffectRecipient;
    type StoredIntegerSlot = u16;
    type SearchPlan = crate::LibrarySearchPlan;
    type ShuffleRegion = MagicLibraryRegion;
    type ObjectOwner = crate::ResolutionObjectOwnerSpec;
    type RegionCardRegion = vizier_rules::RegionKind;
    type RegionCardFilter = Vec<crate::PermanentType>;
    type CopySubject = EffectRecipient;
    type CopySpec = crate::compiler_copy_token::CopyTokenSpec;
    type Designation = MagicDesignation;
    type ObjectDesignation = ObjectDesignation;
    type DesignationRecipient = EffectRecipient;
    type LifeAmount = NumberExpr;
    type LifeRecipient = EffectRecipient;
    type DrawCount = NumberExpr;
    type DrawLifeCount = crate::compiler_draw_life::DrawLifeCount;
    type DrawRecipient = EffectRecipient;
    type DamagePermanentTypes = Vec<crate::PermanentType>;
    type DamageSubtypes = Vec<String>;
    type DamageKeyword = Option<crate::KeywordConstraint>;
    type DamageAmount = NumberExpr;
    type DamageRecipient = EffectRecipient;
    type DamageKind = ();
    type PreventionAmount = DamagePreventionAmount;
    type PreventionSubject = DamagePreventionSubject;
    type DamageSource = DamageSourceSpec;
    type PreventionKind = PreventedDamageKind;
    type PreventionRider = DamagePreventionRider;
    type ReplacementAmount = DamageReplacementAmount;
    type ReplacementRecipient = EffectRecipient;
    type ReplacementOutcome = DamageReplacementOutcome;
    type Characteristics = MagicCharacteristicKeys;
    type CharacteristicAmount = NumberExpr;
    type StaticCharacteristicAmount = i64;
    type CharacteristicExpression = crate::CharacteristicExpression;
    type BaseCharacteristicValue = crate::BasePowerToughnessValue;
    type CharacteristicRecipient = EffectRecipient;
    type CharacteristicSelector = crate::StaticPermanentSelector;
    type CharacteristicCount = crate::CharacteristicCount;
    type LinkedMovementRecipient = crate::EffectRecipient;
    type LinkedMovementKind = crate::LinkedExileProcedureKind;
    type OptionalEffect = Box<super::EffectSpec>;
    type MovementDestination = crate::ZoneMoveDestination;
    type MovementFollowup = Option<SourceMovementFollowup>;
    type MovementObject = u16;
    type MovementEntry = Option<(crate::CounterKind, u16)>;
    type TargetMovement = crate::TargetMoveSpec;
    type MovementSetSelection = MagicMovementSetSelection;
    type AttachedMovementPolicy = MagicAttachedMovementPolicy;
    type CounterChangeAmount = crate::CounterChangeAmount;
    type CounterRecipient = EffectRecipient;
    type CounterSetSelection = MagicCounterSetSelection;
    type CounterKind = crate::CounterKind;
    type PlayerCounterAmount = i64;
    type PlayerCounterRecipients = crate::PlayerCounterRecipients;
    type CounterDistributionAmount = NumberExpr;
    type CounterCountSource = super::CounterCountSource;
    type CharacteristicSetSelection = MagicCharacteristicSetSelection;
    type CharacteristicRider = Option<crate::GrantedKeyword>;
}

/// A counter placement can require a current keyword on each selected object.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MagicCounterSetSelection {
    pub selector: crate::ObjectSetSelector,
    pub required_keyword: Option<crate::GrantedKeyword>,
    /// Request one simultaneous proposal for the entire selector.
    pub explicit_simultaneous: bool,
}

impl From<crate::ObjectSetSelector> for MagicCounterSetSelection {
    fn from(selector: crate::ObjectSetSelector) -> Self {
        Self {
            selector,
            required_keyword: None,
            explicit_simultaneous: false,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MagicCharacteristic {
    Power,
    Toughness,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MagicCharacteristicKeys;

impl vizier_content_text::characteristics::CharacteristicKeys<2> for MagicCharacteristicKeys {
    type Key = MagicCharacteristic;
    const KEYS: [Self::Key; 2] = [MagicCharacteristic::Power, MagicCharacteristic::Toughness];
}

/// The relation applied to a characteristic modifier's selected set.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MagicCharacteristicSetRelation {
    Any,
    AttachedCreatureAndSharedTypes,
}

/// Magic retains its color/combat filters and the selected-set capture policy.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MagicCharacteristicSetSelection {
    pub color: Option<crate::ManaColor>,
    pub attacking: bool,
    pub blocking: bool,
    pub exclude_source: bool,
    pub relation: MagicCharacteristicSetRelation,
    pub selector: Option<crate::ObjectSetSelector>,
}

/// Magic owns set filtering and the optional object-owner reference.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MagicMovementSetSelection {
    pub selector: crate::ObjectSetSelector,
    pub object_owner: Option<EffectRecipient>,
}

/// Magic owns tapped entry and library shuffling after an attachment move.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct MagicAttachedMovementPolicy {
    pub tapped: bool,
    pub shuffle_library: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MagicDesignation {
    Monarch,
    Initiative,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ObjectDesignation {
    Prepared,
    Solved,
    Suspected,
}

pub type EffectPrimitive = vizier_content_text::effect::EffectPrimitive<MagicEffectVocabulary>;

/// Success-gated movement procedures; attachment entry keeps its game-owned form policy.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum SourceMovementFollowup {
    Effects(Vec<super::EffectSpec>),
    AttachOrBecomeNonAura {
        upkeep_damage: i64,
        granted_ability_ordinal: u32,
    },
}

/// Shared movement with Magic's success-gated, ordered continuation.
/// None and Some(empty) retain distinct authoring hashes.
pub type SourceMovement = vizier_content_text::effect::SourceMovement<
    crate::ZoneMoveDestination,
    Option<SourceMovementFollowup>,
    vizier_rules::RegionKind,
>;

/// A library selected through Magic's player vocabulary. This narrow leaf keeps
/// other region kinds unrepresentable without extending Magic's hash/admission.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct MagicLibraryRegion {
    pub player: crate::EffectPlayer,
}

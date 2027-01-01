use crate::program_hash::hash_capability;
use std::collections::BTreeSet;
use std::fmt;

use vizier_core::{CanonicalHasher, Hash256};

#[path = "ruleset_semantics.rs"]
mod semantics;
use semantics::SemanticBuilder;

use crate::{
    ActionKind, CapabilityIr, NativeRegistryIr, NativeSignatureIr, NativeSuspension,
    NativeVisibility, ProgramAction, ProgramIr, ProgramKind, ProgramQuery, ProposalKind, QueryKind,
    ValueType, VerificationError, VerificationReport, verify,
};

pub type Ruleset = RulesetIr<ActionKind>;
pub type RulesetBuilder = RulesetBuilderIr<ActionKind>;
pub type RulesetError = RulesetErrorIr<ActionKind>;
pub type SemanticDescriptor = SemanticDescriptorIr<ActionKind>;

pub const RULESET_VERSION: u32 = 0;

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum SemanticNamespace {
    Supertype,
    CardType,
    Subtype,
    KeywordAbility,
    Mechanic,
    CardName,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SemanticDescriptorIr<A> {
    pub namespace: SemanticNamespace,
    pub external_id: String,
    pub schema_version: u32,
    pub content_hash: Hash256,
    pub required_capabilities: BTreeSet<CapabilityIr<A>>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RulesetIr<A> {
    version: u32,
    semantics: std::sync::Arc<[SemanticDescriptorIr<A>]>,
    native_registry: NativeRegistryIr<A>,
    capabilities: BTreeSet<CapabilityIr<A>>,
    hash: Hash256,
}

impl<A: ProgramAction> RulesetIr<A> {
    #[must_use]
    pub const fn version(&self) -> u32 {
        self.version
    }

    #[must_use]
    pub fn semantics(&self) -> &[SemanticDescriptorIr<A>] {
        &self.semantics
    }

    #[must_use]
    pub fn semantic(
        &self,
        namespace: SemanticNamespace,
        external_id: &str,
    ) -> Option<&SemanticDescriptorIr<A>> {
        self.semantics
            .binary_search_by(|entry| {
                (entry.namespace, entry.external_id.as_str()).cmp(&(namespace, external_id))
            })
            .ok()
            .and_then(|index| self.semantics.get(index))
    }

    #[must_use]
    pub fn to_builder(&self) -> RulesetBuilderIr<A> {
        RulesetBuilderIr {
            version: self.version,
            semantics: SemanticBuilder::from_base(self.semantics.clone()),
            native_registry: self.native_registry.clone(),
            capabilities: self.capabilities.clone(),
        }
    }

    #[must_use]
    pub const fn native_registry(&self) -> &NativeRegistryIr<A> {
        &self.native_registry
    }

    #[must_use]
    pub const fn capabilities(&self) -> &BTreeSet<CapabilityIr<A>> {
        &self.capabilities
    }

    #[must_use]
    pub const fn hash(&self) -> Hash256 {
        self.hash
    }

    /// Verifies a program against this frozen ruleset.
    ///
    /// # Errors
    ///
    /// Returns a verifier error or a missing-capability error before execution.
    pub fn verify<Q: ProgramQuery<A>, C: crate::ProgramContribution>(
        &self,
        program: &ProgramIr<Q, A, C>,
    ) -> Result<VerificationReport, RulesetErrorIr<A>> {
        self.require_capabilities(&program.required_capabilities)?;
        verify(program, &self.native_registry).map_err(RulesetErrorIr::Verification)
    }

    /// Checks that all requested capabilities exist in this frozen ruleset.
    ///
    /// # Errors
    ///
    /// Returns the first missing capability in stable ordering.
    pub fn require_capabilities(
        &self,
        required: &BTreeSet<CapabilityIr<A>>,
    ) -> Result<(), RulesetErrorIr<A>> {
        if let Some(capability) = required.difference(&self.capabilities).next() {
            return Err(RulesetErrorIr::MissingCapability(*capability));
        }
        Ok(())
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RulesetBuilderIr<A> {
    version: u32,
    semantics: SemanticBuilder<A>,
    native_registry: NativeRegistryIr<A>,
    capabilities: BTreeSet<CapabilityIr<A>>,
}

impl<A: ProgramAction> Default for RulesetBuilderIr<A> {
    fn default() -> Self {
        Self::new(RULESET_VERSION)
    }
}

impl<A: ProgramAction> RulesetBuilderIr<A> {
    #[must_use]
    pub fn new(version: u32) -> Self {
        Self {
            version,
            semantics: SemanticBuilder::default(),
            native_registry: NativeRegistryIr::default(),
            capabilities: BTreeSet::new(),
        }
    }

    pub fn provide_capability(&mut self, capability: CapabilityIr<A>) {
        self.capabilities.insert(capability);
    }

    /// Registers a versioned semantic vocabulary entry.
    ///
    /// # Errors
    ///
    /// Returns a typed error without changing the builder when the descriptor
    /// is invalid or its `(namespace, external_id)` key is already present.
    pub fn register_semantic(
        &mut self,
        descriptor: SemanticDescriptorIr<A>,
    ) -> Result<(), RulesetErrorIr<A>> {
        validate_semantic(&descriptor)?;
        if self
            .semantics
            .get(descriptor.namespace, &descriptor.external_id)
            .is_some()
        {
            return Err(RulesetErrorIr::DuplicateSemantic {
                namespace: descriptor.namespace,
                external_id: descriptor.external_id,
            });
        }
        self.semantics.insert(descriptor);
        Ok(())
    }

    /// Registers a semantic, or widens the registered one's required
    /// capabilities to include the descriptor's when it already exists with
    /// the same identity. A ruleset extended card set by card set thus arrives
    /// at the capability union a single registration over all the cards
    /// computes; a differing identity is still a conflict.
    ///
    /// # Errors
    ///
    /// Returns a typed error without changing the builder for an invalid
    /// descriptor or one whose identity differs from the registered one's.
    pub fn extend_semantic(
        &mut self,
        descriptor: SemanticDescriptorIr<A>,
    ) -> Result<(), RulesetErrorIr<A>> {
        validate_semantic(&descriptor)?;
        match self
            .semantics
            .get(descriptor.namespace, &descriptor.external_id)
        {
            None => self.semantics.insert(descriptor),
            Some(existing)
                if existing.schema_version == descriptor.schema_version
                    && existing.content_hash == descriptor.content_hash =>
            {
                if !descriptor
                    .required_capabilities
                    .is_subset(&existing.required_capabilities)
                {
                    let mut extended = existing.clone();
                    extended
                        .required_capabilities
                        .extend(descriptor.required_capabilities);
                    self.semantics.insert(extended);
                }
            }
            Some(_) => {
                return Err(RulesetErrorIr::ConflictingSemantic {
                    namespace: descriptor.namespace,
                    external_id: descriptor.external_id,
                });
            }
        }
        Ok(())
    }

    /// Registers a native mechanic contract under a stable operation ID.
    ///
    /// # Errors
    ///
    /// Returns a typed error without changing the builder for an incomplete,
    /// mismatched, or duplicate contract.
    pub fn register_native(
        &mut self,
        operation_id: u32,
        signature: NativeSignatureIr<A>,
    ) -> Result<(), RulesetErrorIr<A>> {
        validate_native(operation_id, &signature)?;
        self.native_registry
            .register(operation_id, signature)
            .map_err(RulesetErrorIr::Verification)?;
        self.capabilities
            .insert(CapabilityIr::NativeMechanic(operation_id));
        Ok(())
    }

    /// Validates dependencies and freezes deterministic registry ordering.
    ///
    /// # Errors
    ///
    /// Returns a typed error when the version is unsupported or a semantic or
    /// native contract requires a capability the builder does not provide.
    pub fn freeze(self) -> Result<RulesetIr<A>, RulesetErrorIr<A>> {
        if self.version != RULESET_VERSION {
            return Err(RulesetErrorIr::UnsupportedVersion(self.version));
        }
        for descriptor in self.semantics.iter() {
            require_capabilities(&self.capabilities, &descriptor.required_capabilities)?;
        }
        for (_, signature) in self.native_registry.iter() {
            require_capabilities(&self.capabilities, &signature.required_capabilities)?;
        }
        let semantics = self.semantics.freeze();
        let hash = ruleset_hash(
            self.version,
            &semantics,
            &self.native_registry,
            &self.capabilities,
        );
        Ok(RulesetIr {
            version: self.version,
            semantics,
            native_registry: self.native_registry,
            capabilities: self.capabilities,
            hash,
        })
    }
}

fn validate_semantic<A: ProgramAction>(
    descriptor: &SemanticDescriptorIr<A>,
) -> Result<(), RulesetErrorIr<A>> {
    if descriptor.external_id.is_empty() || descriptor.schema_version == 0 {
        return Err(RulesetErrorIr::InvalidSemantic);
    }
    Ok(())
}

fn validate_native<A: ProgramAction>(
    operation_id: u32,
    signature: &NativeSignatureIr<A>,
) -> Result<(), RulesetErrorIr<A>> {
    if signature.capability != CapabilityIr::NativeMechanic(operation_id) {
        return Err(RulesetErrorIr::NativeCapabilityMismatch(operation_id));
    }
    if signature.semantic_version == 0
        || signature.provenance.is_empty()
        || signature.allowed_program_kinds.is_empty()
    {
        return Err(RulesetErrorIr::IncompleteNativeContract(operation_id));
    }
    let query_capabilities = signature
        .allowed_queries
        .iter()
        .filter_map(|query| query_capability(*query));
    let proposal_capabilities = signature
        .allowed_proposals
        .iter()
        .map(|proposal| proposal_capability(*proposal));
    if query_capabilities
        .chain(proposal_capabilities)
        .any(|capability| !signature.required_capabilities.contains(&capability))
    {
        return Err(RulesetErrorIr::IncompleteNativeContract(operation_id));
    }
    Ok(())
}

const fn query_capability<A: ProgramAction>(query: QueryKind) -> Option<CapabilityIr<A>> {
    match query {
        QueryKind::Cost => Some(CapabilityIr::CostCalculation),
        QueryKind::TargetLegal => Some(CapabilityIr::TargetValidation),
        QueryKind::Controller => Some(CapabilityIr::ControllerQuery),
        QueryKind::Owner | QueryKind::ObjectOwner => Some(CapabilityIr::OwnerQuery),
        QueryKind::RegionObjectCount => Some(CapabilityIr::RegionQuery),
        QueryKind::PlayerNonhandSpellsCastThisTurn
        | QueryKind::LibraryTopSharesSourceCreatureType
        | QueryKind::OwnedCommandersOnBattlefieldOrCommand
        | QueryKind::PlayerControlsOwnCommander
        | QueryKind::MeldCandidates
        | QueryKind::EmergeSacrificeToughness
        | QueryKind::ObjectManaValue
        | QueryKind::SpellAnnouncedX
        | QueryKind::ObjectTimesKicked
        | QueryKind::ObjectToughness
        | QueryKind::ObjectPower
        | QueryKind::PlayerHandSize
        | QueryKind::PlayerCardsDrawnThisTurn
        | QueryKind::ObjectCastingManaColors
        | QueryKind::ControlledPermanentColorCount
        | QueryKind::ControlledBasicLandTypeCount
        | QueryKind::PlayerSpeed
        | QueryKind::ControlledBasicLandCount
        | QueryKind::ControlledSnowLandCount
        | QueryKind::ControlledCreatureDistinctPowerCount
        | QueryKind::ControlledCreaturesPowerAtLeastCount
        | QueryKind::DistinctManaCosts
        | QueryKind::ObjectSetManaSymbols
        | QueryKind::ControllerDevotion
        | QueryKind::ControlledPermanentCount
        | QueryKind::ControlledCreaturesWithCounterCount
        | QueryKind::OpponentsDamageThisTurn
        | QueryKind::OpponentsCardsDrawnThisTurn
        | QueryKind::PlayerDamageThisTurn
        | QueryKind::PlayerLifeGainedThisTurn
        | QueryKind::PlayerGraveyardCardTypeCount
        | QueryKind::PlayerPartySize
        | QueryKind::FilteredCreatureDeathsThisTurn
        | QueryKind::PlayerSpellsCastThisTurn
        | QueryKind::ObjectCounterCount
        | QueryKind::DamageUntilLethal
        | QueryKind::DamageUntilLethalFromResolving
        | QueryKind::ObjectReferenceCounterCount
        | QueryKind::CreatorCounterCount
        | QueryKind::DepartedObjectHadCounters
        | QueryKind::ResolvingSourceCounterCount
        | QueryKind::VoidCondition
        | QueryKind::CreaturesDiedThisTurn
        | QueryKind::TargetController
        | QueryKind::TargetPower
        | QueryKind::TargetToughness
        | QueryKind::ObjectChosenBasicLandType
        | QueryKind::ObjectChosenColor
        | QueryKind::MatchingChosenColors
        | QueryKind::ObjectColorMask
        | QueryKind::ObjectSetColorMask
        | QueryKind::ObjectCharacteristicCount
        | QueryKind::ObjectOtherBattlefieldSubtypeCount
        | QueryKind::ObjectOtherControlledSubtypeCount
        | QueryKind::SourceCanTransform
        | QueryKind::ObjectStoredInteger
        | QueryKind::ObjectEntryLifePaid
        | QueryKind::ObjectTimesMutated
        | QueryKind::OpponentCount
        | QueryKind::PlayerLifeTotal
        | QueryKind::PlayerStartingLife
        | QueryKind::PlayerFact
        | QueryKind::TurnWindow
        | QueryKind::AnyPlayerLifeAtMost
        | QueryKind::OpponentsAtLeast
        | QueryKind::ControlledPermanentThreshold
        | QueryKind::AbilityActivationsThisTurn
        | QueryKind::PlayerGainedLifeThisTurn
        | QueryKind::PlayerHasCitysBlessing
        | QueryKind::PlayerCelebration
        | QueryKind::PlayerPermanentLeftBattlefieldThisTurn
        | QueryKind::PlayerOpponentsAttackedThisCombat
        | QueryKind::PlayerAttackedThisTurn
        | QueryKind::ObjectAttackedThisTurn
        | QueryKind::ObjectCouldAttackThisTurn
        | QueryKind::ObjectAcquiredByThisTurn
        | QueryKind::ObjectBlockedOrWasBlockedSinceLastUpkeep
        | QueryKind::ActivePlayer
        | QueryKind::ObjectContinuouslyControlledBySinceTurnStart
        | QueryKind::ObjectContinuouslyControlledSinceTimestamp
        | QueryKind::ObjectsAboveSourceByCardTypeCount
        | QueryKind::ObjectDirectlyAboveSourceByCardTypeCount
        | QueryKind::ObjectInRegion
        | QueryKind::ObjectInSet
        | QueryKind::TargetManaValue
        | QueryKind::TargetHasColors
        | QueryKind::PlayerDamageByPermanentTypeThisTurn
        | QueryKind::CurrentObject
        | QueryKind::ObjectInformation
        | QueryKind::ObjectAsTarget
        | QueryKind::CounterableCount
        | QueryKind::ImmediateSuccessor
        | QueryKind::AttachedObject
        | QueryKind::AttachedObjects
        | QueryKind::SacrificeableObjects
        | QueryKind::ChosenObject
        | QueryKind::ImmediateSuccessorInRegion
        | QueryKind::GrantingObject
        | QueryKind::TargetObject
        | QueryKind::ObjectIsTapped
        | QueryKind::ObjectIsSuspended
        | QueryKind::ObjectIsSuspected
        | QueryKind::SpellManaSpent
        | QueryKind::SpellManaColorsSpent
        | QueryKind::ActivationManaColorsSpent
        | QueryKind::ActivationManaColorMask
        | QueryKind::SpellTimesKicked
        | QueryKind::ConjureMark
        | QueryKind::ConjuredSince
        | QueryKind::IntensityAdded
        | QueryKind::DefendingPlayer
        | QueryKind::AttackedRecipient
        | QueryKind::PlayerAttacksPlayer
        | QueryKind::AttachedPlayer
        | QueryKind::ChosenAnchorWord
        | QueryKind::ChosenPlayer
        | QueryKind::PlayerAttackedPlayerThisTurn
        | QueryKind::PlayerAttackedPlayerLastTurn
        | QueryKind::SoleObject
        | QueryKind::PlayerExtreme
        | QueryKind::PlayerGroupExtreme
        | QueryKind::PlayerCounterExtreme
        | QueryKind::AbilityActionUntaken
        | QueryKind::RememberedPlayer
        | QueryKind::AbilityResolutionsThisTurn
        | QueryKind::AnnouncedShare
        | QueryKind::PermanentCastingMana
        | QueryKind::GiftWasPromised
        | QueryKind::GiftRecipient
        | QueryKind::ModeChooser
        | QueryKind::SpellCastDuringOwnMainPhase
        | QueryKind::SpellWasKicked
        | QueryKind::SpellProwlPaid
        | QueryKind::SpellCastTest
        | QueryKind::ObjectCastTest
        | QueryKind::SpellUsedTeamwork
        | QueryKind::OpponentOfPlayer
        | QueryKind::PlayerSeatedAfter
        | QueryKind::ObjectIsSnow
        | QueryKind::PlayerControlsSnowSwamp
        | QueryKind::ObjectDealtDamageToOpponentThisTurn
        | QueryKind::ObjectExcessDamageThisTurn
        | QueryKind::ProtectedByOpponent
        | QueryKind::ControlExchangePossible
        | QueryKind::TargetHasKeyword
        | QueryKind::PlayersAreOpponents
        | QueryKind::SamePlayer
        | QueryKind::StackCopiesOfCards
        | QueryKind::AttachableToHost
        | QueryKind::SpellObjectTarget
        | QueryKind::TargetIsSnow => Some(CapabilityIr::StateQuery),
        QueryKind::ProposalAffectedIsSource | QueryKind::ProposalDamageAmount => {
            Some(CapabilityIr::DamagePrevention)
        }
        QueryKind::Permission
        | QueryKind::Restrictions
        | QueryKind::Characteristics
        | QueryKind::Visibility
        | QueryKind::Terminal
        | QueryKind::TargetSetSize
        | QueryKind::ObjectSetSize
        | QueryKind::CounterKindTag
        | QueryKind::PlayerSetSize
        | QueryKind::PlayerInSet
        | QueryKind::PlayerLifeMayBecome
        | QueryKind::PlayerCopies
        | QueryKind::PlayerCount
        | QueryKind::TargetMatchesCharacteristics
        | QueryKind::ObjectHasCardName => None,
    }
}

const fn proposal_capability<A: ProgramAction>(proposal: ProposalKind) -> CapabilityIr<A> {
    match proposal {
        ProposalKind::Damage => CapabilityIr::DamageProposal,
        ProposalKind::LifeChange => CapabilityIr::LifeChangeProposal,
        ProposalKind::ZoneMove | ProposalKind::DestroyObjects => CapabilityIr::ZoneMoveProposal,
        ProposalKind::Draw => CapabilityIr::DrawProposal,
        ProposalKind::CounterChange => CapabilityIr::CounterChangeProposal,
        ProposalKind::CreateToken | ProposalKind::CreateTokenCopy => {
            CapabilityIr::CreateTokenProposal
        }
        ProposalKind::Discard => CapabilityIr::DiscardProposal,
        ProposalKind::TapState => CapabilityIr::TapStateProposal,
        ProposalKind::Reveal => CapabilityIr::RevealProposal,
        ProposalKind::RecordChosenValue => CapabilityIr::ChoiceRecordProposal,
    }
}

fn require_capabilities<A: ProgramAction>(
    provided: &BTreeSet<CapabilityIr<A>>,
    required: &BTreeSet<CapabilityIr<A>>,
) -> Result<(), RulesetErrorIr<A>> {
    if let Some(capability) = required.difference(provided).next() {
        return Err(RulesetErrorIr::MissingCapability(*capability));
    }
    Ok(())
}

fn ruleset_hash<A: ProgramAction>(
    version: u32,
    semantics: &[SemanticDescriptorIr<A>],
    native_registry: &NativeRegistryIr<A>,
    capabilities: &BTreeSet<CapabilityIr<A>>,
) -> Hash256 {
    let mut hash = CanonicalHasher::new(b"vizier-ruleset-v1");
    hash.u32(version);
    hash.u64(semantics.len() as u64);
    for descriptor in semantics {
        hash.tag(semantic_namespace_tag(descriptor.namespace));
        hash.bytes(descriptor.external_id.as_bytes());
        hash.u32(descriptor.schema_version);
        hash.hash(descriptor.content_hash);
        hash_capabilities(&mut hash, &descriptor.required_capabilities);
    }
    hash.u64(native_registry.iter().count() as u64);
    for (operation_id, signature) in native_registry.iter() {
        hash.u32(operation_id);
        hash_signature(&mut hash, signature);
    }
    hash_capabilities(&mut hash, capabilities);
    hash.finish()
}

fn hash_signature<A: ProgramAction>(hash: &mut CanonicalHasher, signature: &NativeSignatureIr<A>) {
    hash_value_types(hash, &signature.inputs);
    match signature.output {
        Some(output) => {
            hash.bool(true);
            hash_value_type(hash, output);
        }
        None => hash.bool(false),
    }
    hash_capability(hash, signature.capability);
    hash_capabilities(hash, &signature.required_capabilities);
    hash.u32(signature.semantic_version);
    hash.bytes(signature.provenance.as_bytes());
    hash.u64(signature.allowed_program_kinds.len() as u64);
    for kind in &signature.allowed_program_kinds {
        hash.tag(program_kind_tag(*kind));
    }
    hash.u64(signature.allowed_queries.len() as u64);
    for query in &signature.allowed_queries {
        hash.tag(query_kind_tag(*query));
    }
    hash.u64(signature.allowed_proposals.len() as u64);
    for proposal in &signature.allowed_proposals {
        hash.tag(proposal_kind_tag(*proposal));
    }
    hash.tag(match signature.visibility {
        NativeVisibility::PublicOnly => 1,
        NativeVisibility::ControllerPrivate => 2,
        NativeVisibility::RulesAuthority => 3,
    });
    hash.tag(match signature.suspension {
        NativeSuspension::Never => 1,
        NativeSuspension::TypedContinuation => 2,
    });
    hash.u64(signature.base_work);
    hash.u64(signature.per_item_work);
    hash.u32(u32::from(signature.codec_version));
}

fn hash_value_types(hash: &mut CanonicalHasher, values: &[ValueType]) {
    hash.u64(values.len() as u64);
    for value in values {
        hash_value_type(hash, *value);
    }
}

fn hash_capabilities<A: ProgramAction>(
    hash: &mut CanonicalHasher,
    capabilities: &BTreeSet<CapabilityIr<A>>,
) {
    hash.u64(capabilities.len() as u64);
    for capability in capabilities {
        hash_capability(hash, *capability);
    }
}

const fn semantic_namespace_tag(namespace: SemanticNamespace) -> u8 {
    match namespace {
        SemanticNamespace::Supertype => 1,
        SemanticNamespace::CardType => 2,
        SemanticNamespace::Subtype => 3,
        SemanticNamespace::KeywordAbility => 4,
        SemanticNamespace::Mechanic => 5,
        SemanticNamespace::CardName => 6,
    }
}

const fn program_kind_tag(kind: ProgramKind) -> u8 {
    match kind {
        ProgramKind::Resolution => 1,
        ProgramKind::ActivatedCost => 2,
        ProgramKind::TriggerCondition => 3,
        ProgramKind::TriggerResolution => 4,
        ProgramKind::Replacement => 5,
        ProgramKind::ContinuousContribution => 6,
        ProgramKind::StateBasedAction => 7,
        ProgramKind::ProjectionContribution => 8,
        ProgramKind::TriggerEventCondition => 9,
    }
}

const fn query_kind_tag(kind: QueryKind) -> u8 {
    kind.tag()
}

const fn proposal_kind_tag(kind: ProposalKind) -> u8 {
    kind.tag()
}

const fn value_type_tag(value: ValueType) -> u8 {
    match value {
        ValueType::Bool => 1,
        ValueType::Int => 2,
        ValueType::Player => 3,
        ValueType::Object => 4,
        ValueType::ObjectSet => 5,
        ValueType::Region => 6,
        ValueType::Definition => 7,
        ValueType::Ability => 8,
        ValueType::Target => 9,
        ValueType::TargetSet => 10,
        ValueType::Cost => 11,
        ValueType::Payment => 12,
        ValueType::Characteristics => 13,
        ValueType::Duration => 14,
        ValueType::ScheduleBoundary => 21,
        ValueType::EventProposal => 15,
        ValueType::EventSet => 16,
        ValueType::DecisionOptionSet => 17,
        ValueType::Visibility => 18,
        ValueType::Unit => 19,
        ValueType::PlayerSet => 20,
        ValueType::Subtype => 22,
        ValueType::DamageResult => 23,
        ValueType::EntryValueDomain => 24,
        ValueType::VoteDomain => 30,
        ValueType::CapturedRule => 25,
        ValueType::CombatMembership => 26,
        ValueType::CardName => 27,
        ValueType::Color => 28,
        ValueType::BasicLandType => 29,
        ValueType::CounterKind => 31,
    }
}

fn hash_value_type(hash: &mut CanonicalHasher, value: ValueType) {
    hash.tag(value_type_tag(value));
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum RulesetErrorIr<A> {
    UnsupportedVersion(u32),
    InvalidSemantic,
    DuplicateSemantic {
        namespace: SemanticNamespace,
        external_id: String,
    },
    ConflictingSemantic {
        namespace: SemanticNamespace,
        external_id: String,
    },
    NativeCapabilityMismatch(u32),
    IncompleteNativeContract(u32),
    MissingCapability(CapabilityIr<A>),
    Verification(VerificationError),
    /// A program arms a delayed or reflexive ability (rules 603.7 and
    /// 603.12), and its ability links none.
    UnlinkedFollowUp,
}

impl<A: ProgramAction> fmt::Display for RulesetErrorIr<A> {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::UnsupportedVersion(version) => {
                write!(formatter, "unsupported ruleset version {version}")
            }
            Self::InvalidSemantic => formatter.write_str("invalid semantic descriptor"),
            Self::UnlinkedFollowUp => {
                formatter.write_str("an ability arms a follow-up ability that it does not link")
            }
            Self::DuplicateSemantic {
                namespace,
                external_id,
            } => write!(
                formatter,
                "duplicate {namespace:?} semantic {external_id:?}"
            ),
            Self::ConflictingSemantic {
                namespace,
                external_id,
            } => write!(
                formatter,
                "conflicting {namespace:?} semantic {external_id:?}"
            ),
            Self::NativeCapabilityMismatch(operation_id) => write!(
                formatter,
                "native operation {operation_id} has a mismatched capability"
            ),
            Self::IncompleteNativeContract(operation_id) => {
                write!(
                    formatter,
                    "native operation {operation_id} has an incomplete contract"
                )
            }
            Self::MissingCapability(capability) => {
                write!(formatter, "ruleset does not provide {capability:?}")
            }
            Self::Verification(error) => error.fmt(formatter),
        }
    }
}

impl<A: ProgramAction> std::error::Error for RulesetErrorIr<A> {
    fn source(&self) -> Option<&(dyn std::error::Error + 'static)> {
        match self {
            Self::Verification(error) => Some(error),
            _ => None,
        }
    }
}

#[cfg(test)]
mod tests {
    use crate::{Capability, NativeSignature};

    use super::*;

    fn native_signature(operation_id: u32) -> NativeSignature {
        NativeSignature {
            inputs: vec![ValueType::Object],
            output: None,
            capability: Capability::NativeMechanic(operation_id),
            required_capabilities: BTreeSet::from([Capability::ControllerQuery]),
            semantic_version: 1,
            provenance: "vizier.test".to_owned(),
            allowed_program_kinds: BTreeSet::from([ProgramKind::Resolution]),
            allowed_queries: BTreeSet::from([QueryKind::Controller]),
            allowed_proposals: BTreeSet::new(),
            visibility: NativeVisibility::RulesAuthority,
            suspension: NativeSuspension::Never,
            base_work: 1,
            per_item_work: 1,
            codec_version: 0,
        }
    }

    #[test]
    fn freeze_is_deterministic_and_checks_dependencies() {
        let mut missing = RulesetBuilder::default();
        missing
            .register_native(7, native_signature(7))
            .expect("native registration");
        assert_eq!(
            missing.freeze().expect_err("missing dependency"),
            RulesetError::MissingCapability(Capability::ControllerQuery)
        );

        let build = |reverse: bool| {
            let mut builder = RulesetBuilder::default();
            builder.provide_capability(Capability::ControllerQuery);
            if reverse {
                builder
                    .register_native(8, native_signature(8))
                    .expect("native eight");
                builder
                    .register_native(7, native_signature(7))
                    .expect("native seven");
            } else {
                builder
                    .register_native(7, native_signature(7))
                    .expect("native seven");
                builder
                    .register_native(8, native_signature(8))
                    .expect("native eight");
            }
            builder.freeze().expect("frozen ruleset")
        };
        assert_eq!(build(false).hash(), build(true).hash());
    }

    #[test]
    fn duplicate_registration_keeps_original_contract() {
        let mut builder = RulesetBuilder::default();
        builder.provide_capability(Capability::ControllerQuery);
        let original = native_signature(7);
        builder
            .register_native(7, original.clone())
            .expect("first registration");
        let mut conflicting = original.clone();
        conflicting.base_work = 99;
        assert!(builder.register_native(7, conflicting).is_err());
        let ruleset = builder.freeze().expect("frozen ruleset");
        assert_eq!(ruleset.native_registry().get(7), Some(&original));
    }
}

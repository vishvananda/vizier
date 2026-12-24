//! Explicit semantic roots and completed hypotheses for production execution.

use crate::game::error::EngineFault;
use vizier_content_magic::CardDefId;
use vizier_core::PlayerId;

use crate::state::{CombatStage, ManaKind, PhaseKind, StepKind, ZoneKind};
use crate::{AnalysisHandle, AnalysisKnownCard, AnalysisPermanentFacts};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SimulationProfileId {
    PrintedCombatV1,
    DeclaredPrintedCombatV1,
    DeclaredTapDamageV1,
    DeclaredTargetedSpellsV1,
    Unsupported,
}

impl SimulationProfileId {
    #[must_use]
    pub const fn is_declared(self) -> bool {
        matches!(
            self,
            Self::DeclaredPrintedCombatV1
                | Self::DeclaredTapDamageV1
                | Self::DeclaredTargetedSpellsV1
        )
    }
    #[must_use]
    pub const fn supports_abilities(self) -> bool {
        matches!(
            self,
            Self::DeclaredTapDamageV1 | Self::DeclaredTargetedSpellsV1
        )
    }
}

/// Public turn counters only; no authoritative turn/event identifiers.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SimulationPlayer {
    pub id: PlayerId,
    pub opening_hand: crate::state::OpeningHandState,
    pub life: i64,
    pub lands_played: i64,
    pub cards_drawn: i64,
    pub spells_cast: i64,
    pub attacks_declared: i64,
    pub floating_mana: [i64; 6],
    /// Ordered current pool, including staged sources, for the recipient only.
    /// Opponent order is not revealed by the public color counts.
    pub known_mana_order: Option<Vec<ManaKind>>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SimulationTiming {
    pub ordinal: u64,
    pub active_player: PlayerId,
    pub phase: PhaseKind,
    pub step: Option<StepKind>,
    pub priority_holder: Option<PlayerId>,
    pub passed: Vec<PlayerId>,
    pub stack_count: u32,
    pub combat_active: bool,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SimulationPermanent {
    pub handle: AnalysisHandle,
    pub facts: AnalysisPermanentFacts,
    /// Whether this permanent has remained under its current controller since
    /// the current turn began. It is not an engine timestamp or event ID.
    pub controlled_since_turn_start: bool,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SimulationAttacker {
    pub attacker: AnalysisHandle,
    pub defender: PlayerId,
    pub block_status: super::SimulationBlockStatus,
}

/// Current public combat relationships. Pending assignments contain only the
/// recipient's own choices; completed damage omits dead historical references.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SimulationCombat {
    pub stage: CombatStage,
    pub attackers: Vec<SimulationAttacker>,
    pub blockers: Vec<(AnalysisHandle, AnalysisHandle)>,
    pub damage_pending: bool,
    pub assigned_damage: Vec<super::SimulationDamage>,
}

/// A whole payment by handle: the sources to activate in order, the
/// floating mana to spend, one pool index per mana, and the permanents
/// sacrificed for additional costs.
#[derive(Debug, Clone, Default, PartialEq, Eq, PartialOrd, Ord)]
pub struct SimulationPaymentSelection {
    pub assist_player: Option<PlayerId>,
    pub assist_amount: Option<i64>,
    /// Exact life paid for Phyrexian symbols, using only the named mana for the rest.
    pub phyrexian_life: u32,
    pub sources: Vec<SimulationManaActivation>,
    pub triggered_mana: super::SemanticPaymentTriggeredMana,
    /// Graph-local handles for effect-based mana, in activation order.
    pub special_sources: Vec<super::SemanticEffectHandle>,
    pub floating: Vec<u32>,
    pub floating_assignments: Vec<crate::FloatingManaAssignment>,
    pub sacrifices: Vec<AnalysisHandle>,
    /// Counters named for a cost of counters of any kind.
    pub counters: Vec<super::SemanticCounterOffer>,
}

#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord)]
pub struct SimulationManaActivation {
    pub source: AnalysisHandle,
    pub ordinal: u32,
    pub mana: Option<crate::state::ManaPick>,
    pub counters_removed: Option<u32>,
    pub sacrifice: Option<AnalysisHandle>,
}

impl SimulationManaActivation {
    #[must_use]
    pub const fn is_delve(&self) -> bool {
        crate::game::payment::delve::is_delve_ordinal(self.ordinal)
    }
}

/// The viewer's own staged creature-spell payment. Activation order is retained
/// because generic spending can leave different colors from the same multiset.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SimulationPayment {
    pub player: PlayerId,
    pub announcement: super::SimulationAnnouncement,
    pub targets: Vec<super::SimulationStackTarget>,
    pub selected: Vec<SimulationManaActivation>,
    /// Floating mana chosen for the payment, one mana each, by its position
    /// in the payer's observed pool counted one mana at a time.
    pub floating: Vec<u32>,
}

/// Recipient-owned cleanup choice. Candidates are canonical, snapshot-local
/// hand handles; no transaction, decision or authoritative object IDs appear.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SimulationCleanupDiscard {
    pub player: PlayerId,
    pub minimum: u32,
    pub maximum: u32,
    pub candidates: Vec<AnalysisHandle>,
}

/// Public evidence sufficient to derive each sampled actor's private memory.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SimulationMemoryBasis {
    StandardMulliganOnly,
    Unsupported,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SimulationOpeningBottom {
    /// Optional pregame placement rather than mandatory mulligan bottoming.
    pub begins_on_battlefield: bool,
    pub player: PlayerId,
    pub count: u32,
    pub candidates: Vec<AnalysisHandle>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SimulationKnownPosition {
    /// Index normalized to bottom-to-top, independent of region storage order.
    pub index: u32,
    pub card: AnalysisHandle,
}

/// `known` is a multiset. Identity alone never establishes an index. Unknown
/// slots are represented by count minus `known.len()`, with no owner/provenance.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SimulationZoneKnowledge {
    pub kind: ZoneKind,
    pub owner: Option<PlayerId>,
    pub count: u32,
    pub known: Vec<AnalysisKnownCard>,
    pub positions: Vec<SimulationKnownPosition>,
    /// Public domain constraint, not a per-card owner disclosure. The initial
    /// profile has no cross-owner hidden-zone moves.
    pub allowed_unknown_owners: Vec<PlayerId>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SimulationKnowledgeAdmission {
    Complete,
    UnsupportedPositionTracking,
    UnsupportedKnowledgeLifetime,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SimulationObservation {
    pub profile: SimulationProfileId,
    pub cardpack_hash: vizier_core::Hash256,
    pub viewer: PlayerId,
    pub players: Vec<SimulationPlayer>,
    pub timing: SimulationTiming,
    pub battlefield: Vec<SimulationPermanent>,
    pub combat: Option<SimulationCombat>,
    pub stack: Vec<super::SimulationStackEntry>,
    pub past_permanents: Vec<super::SimulationPastPermanent>,
    pub past_spells: Vec<super::SimulationPastSpell>,
    pub target_choice: Option<super::SimulationTargetChoice>,
    pub payment: Option<SimulationPayment>,
    pub cleanup: Option<SimulationCleanupDiscard>,
    pub opening_bottom: Option<SimulationOpeningBottom>,
    pub memory_basis: SimulationMemoryBasis,
    /// Public, caller-authorized inventories. Empty for the whole-pack profile;
    /// declared profiles bind exactly two canonical owner/definition multisets.
    pub declared_decks: Vec<SimulationDecklist>,
    pub zones: Vec<SimulationZoneKnowledge>,
    pub ante: bool,
    pub knowledge: SimulationKnowledgeAdmission,
}

pub const SIMULATION_SCHEMA_VERSION: u32 = 10;

impl SimulationObservation {
    pub const SCHEMA_VERSION: u32 = SIMULATION_SCHEMA_VERSION;
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SimulationDecklist {
    pub player: PlayerId,
    pub definitions: Vec<CardDefId>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct HypothesisCard {
    pub definition: CardDefId,
    pub owner: PlayerId,
    pub known_handle: Option<AnalysisHandle>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct HypothesisZone {
    pub kind: ZoneKind,
    pub owner: Option<PlayerId>,
    /// A complete, explicitly assumed bottom-to-top sequence.
    pub cards: Vec<HypothesisCard>,
}

/// Maximum total one-unit mana across the admitted battlefield.
pub const MAX_SIMULATION_MANA_UNITS: usize = super::MAX_COMBAT_ANALYSIS_PERMANENTS;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SimulationManaPool {
    pub player: PlayerId,
    /// Complete assumed current order; no authoritative source or event IDs.
    pub order: Vec<ManaKind>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SimulationHypothesis {
    pub id: u64,
    pub independent_seed: [u8; 32],
    /// A caller-declared public prior, never an authoritative hidden deck read.
    pub declared_decks: Vec<SimulationDecklist>,
    pub zones: Vec<HypothesisZone>,
    /// Exactly one ordered pool per player, constrained by recipient knowledge.
    pub mana_pools: Vec<SimulationManaPool>,
    pub past_cards: Vec<super::SimulationPastCard>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SimulationError {
    UnsupportedProfile,
    UnsupportedTiming,
    IncompleteKnowledge,
    /// A cost query needs a recipient-unavailable object or region fact.
    /// This is a quote failure, not proof that an issued action is illegal.
    QueryUnavailable,
    /// A visible opaque row has no recipient-permitted card definition for
    /// concrete root construction. Legal issued offers remain dispatchable.
    OpaqueCardIdentity,
    InvalidObservation,
    InvalidHypothesis,
    ContentMismatch,
    Construction,
    /// A counter or identity the adapter owns overflowed.
    Rules,
    /// Production raised a rules fault. The variant names which one; arm
    /// [`crate::game::analysis::fault_capture`] to keep the state it was
    /// raised from.
    RulesFault(EngineFault),
    WorkBudget,
    InvalidAction,
}

impl std::fmt::Display for SimulationError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "simulation: {self:?}")
    }
}
impl std::error::Error for SimulationError {}

//! Explicitly incomplete, viewer-scoped facts for a future bot-owned engine.

use vizier_content_magic::{CardDefId, ManaColor, TokenDefId};
use vizier_core::{Hash256, PlayerId};

use crate::state::{CounterKindId, PhaseKind, StepKind, ZoneKind};

/// Local to exactly one observation. Never an engine ID, action handle, lineage,
/// zone position, or identity that may be compared across observations/viewers.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub struct AnalysisHandle(pub u64);

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum AnalysisIdentity {
    Card(CardDefId),
    Token(TokenDefId),
    Unknown,
}

#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord)]
pub struct AnalysisPermanentFacts {
    pub identity: AnalysisIdentity,
    pub owner: PlayerId,
    pub controller: PlayerId,
    pub tapped: bool,
    pub phased_out: bool,
    pub face_down: bool,
    pub damage: i64,
    pub power: Option<i64>,
    pub toughness: Option<i64>,
    pub counters: Vec<(CounterKindId, i64)>,
    pub colors: Vec<ManaColor>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AnalysisPermanent {
    pub handle: AnalysisHandle,
    pub facts: AnalysisPermanentFacts,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AnalysisKnownCard {
    pub handle: AnalysisHandle,
    pub definition: CardDefId,
    pub owner: PlayerId,
}

/// An unordered multiset: vector indices do not represent zone positions.
/// Unknown slots have no definition or identity. Even a fully known library is
/// not ordered by this boundary; knowledge of positions remains unrepresented.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum AnalysisCardSlot {
    Known(AnalysisKnownCard),
    Unknown,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AnalysisZone {
    pub kind: ZoneKind,
    pub owner: Option<PlayerId>,
    pub cards: Vec<AnalysisCardSlot>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AnalysisPlayer {
    pub id: PlayerId,
    pub life: i64,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AnalysisTurn {
    pub ordinal: u64,
    pub active_player: Option<PlayerId>,
    pub phase: PhaseKind,
    pub step: Option<StepKind>,
}

/// V1 deliberately excludes stack contents, attachments, copy/effect semantics,
/// flow context, zone order and cross-observation knowledge/identity continuity.
/// It is not a checkpoint, playable state or complete semantic observation.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AnalysisObservation {
    pub cardpack_hash: Hash256,
    pub viewer: PlayerId,
    pub turn: AnalysisTurn,
    pub players: Vec<AnalysisPlayer>,
    pub battlefield: Vec<AnalysisPermanent>,
    pub zones: Vec<AnalysisZone>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AnalysisUnavailable {
    PublicSemanticsIncomplete,
}

impl AnalysisObservation {
    pub const SCHEMA_VERSION: u32 = 1;

    /// Uniformly unavailable, even on apparently simple boards. Looking at
    /// private state to vary this result/reason would itself leak information.
    #[must_use]
    pub const fn simulation_admission(&self) -> AnalysisUnavailable {
        AnalysisUnavailable::PublicSemanticsIncomplete
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct InvalidAnalysisViewer;

impl std::fmt::Display for InvalidAnalysisViewer {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter.write_str("analysis viewer is not a player in the current game")
    }
}
impl std::error::Error for InvalidAnalysisViewer {}

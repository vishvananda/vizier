//! Snapshot-local ability and past-incarnation semantics. Neither a stack
//! ability nor a past reference contributes another physical inventory card.

use vizier_core::PlayerId;

use super::{MAX_COMBAT_ANALYSIS_PERMANENTS, SimulationTarget};
use crate::{AnalysisHandle, AnalysisPermanentFacts};

pub const MAX_SIMULATION_STACK_ENTRIES: usize = MAX_COMBAT_ANALYSIS_PERMANENTS;
pub const MAX_SIMULATION_PAST_PERMANENTS: usize = MAX_COMBAT_ANALYSIS_PERMANENTS;
pub const MAX_SIMULATION_PAST_OBJECTS: usize = MAX_COMBAT_ANALYSIS_PERMANENTS;
pub const MAX_SIMULATION_TARGETS: usize = 1;
pub const MAX_SIMULATION_TARGET_CANDIDATES: usize =
    MAX_COMBAT_ANALYSIS_PERMANENTS + MAX_SIMULATION_STACK_ENTRIES + 2;

/// One observation's permitted past-incarnation identity. It must never be
/// derived from an authoritative object, component, event or LKI identifier.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct SimulationPastHandle(pub u64);

/// Persistent public blocking status without its authoritative event sequence.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum SimulationBlockStatus {
    Unblocked,
    Blocked,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum SimulationSourceRef {
    Present(AnalysisHandle),
    Departed(SimulationPastHandle),
}

/// Already-selected targets retain departed incarnations so production target
/// validation can fizzle them. New choices use live `SimulationTarget` only.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum SimulationStackTarget {
    Player(PlayerId),
    PresentCard(AnalysisHandle),
    DepartedCard(SimulationPastHandle),
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum SimulationStackKind {
    Spell {
        card: AnalysisHandle,
        targets: Vec<SimulationStackTarget>,
    },
    ActivatedAbility {
        source: SimulationSourceRef,
        ability_ordinal: u32,
        targets: Vec<SimulationStackTarget>,
    },
}

impl SimulationStackKind {
    #[must_use]
    pub fn targets(&self) -> &[SimulationStackTarget] {
        match self {
            Self::Spell { targets, .. } | Self::ActivatedAbility { targets, .. } => targets,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SimulationStackEntry {
    pub handle: AnalysisHandle,
    pub controller: PlayerId,
    pub kind: SimulationStackKind,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SimulationPastPermanent {
    pub handle: SimulationPastHandle,
    pub facts: AnalysisPermanentFacts,
    pub controlled_since_turn_start: bool,
}

/// An ordinary announcement identified only within this observation.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SimulationAnnouncement {
    Spell {
        card: AnalysisHandle,
    },
    ActivatedAbility {
        source: AnalysisHandle,
        ability_ordinal: u32,
    },
}

impl SimulationAnnouncement {
    #[must_use]
    pub const fn source(self) -> AnalysisHandle {
        match self {
            Self::Spell { card } => card,
            Self::ActivatedAbility { source, .. } => source,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SimulationTargetChoice {
    pub player: PlayerId,
    pub announcement: SimulationAnnouncement,
    pub candidates: Vec<SimulationTarget>,
}

/// Public target closure of a departed physical spell. Payment records, programs,
/// cast-event metadata and authoritative identities are deliberately absent.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SimulationPastSpell {
    pub handle: SimulationPastHandle,
    pub definition: vizier_content_magic::CardDefId,
    pub owner: PlayerId,
    pub controller: PlayerId,
    pub targets: Vec<SimulationStackTarget>,
}

/// A hypothesis-owned continuity witness, never a hidden live component read.
/// `current_card` identifies a physical card already counted in a known zone.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SimulationPastCard {
    pub past: SimulationPastHandle,
    pub current_card: AnalysisHandle,
}

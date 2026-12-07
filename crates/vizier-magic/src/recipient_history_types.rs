use vizier_core::PlayerId;

use super::HistoryError;
use crate::recipient::ObservationCursor;
use crate::state::{
    HistoryFact, HistoryObservation, HistorySpan, RULES_HISTORY_FAMILY_COUNT, RulesHistory,
    RulesHistoryFamily,
};

pub const MAX_HISTORY_RECORDS: usize = 1024;
pub const MAX_HISTORY_FACTS: usize = 1024;
pub const MAX_HISTORY_FLOWS: usize = 64;
pub const MAX_HISTORY_PLAYERS: usize = 64;

/// Recipient-stream identity, not an authoritative flow arena identifier.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub struct HistoryFlowHandle(pub u64);

/// Stream-stable chronological anchor, not a raw turn counter or an
/// export-local `SemanticTurn`. Numeric gaps do not count missed turns.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub struct HistoryTurnHandle(pub u64);

/// Stream-stable snapshot identity. A producer must bridge this to each
/// graph's traversal-local snapshot namespace without joining hidden lineage.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub struct HistorySnapshotHandle(pub u64);

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum HistoryReference {
    /// The exact live handle from the single recipient projection.
    Present(u64),
    Snapshot(HistorySnapshotHandle),
}

pub type StreamHistoryFact = HistoryFact<HistoryReference, HistoryTurnHandle, HistoryFlowHandle>;
pub type StreamRulesHistory = RulesHistory<HistoryReference, HistoryTurnHandle, HistoryFlowHandle>;
pub type StreamHistoryObservation =
    HistoryObservation<HistoryReference, HistoryTurnHandle, HistoryFlowHandle>;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum HistoryUnknown {
    AbsentBaseline,
    MissingSegment,
    UnsupportedEvidence,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum HistoryCoverage {
    Complete,
    Unknown(HistoryUnknown),
}

/// Evidence capabilities, independent of delivery continuity. Only the compact
/// history families belong here; activation/delayed state is separate.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct HistoryCapabilities(u16);

impl HistoryCapabilities {
    pub const ALL: Self = Self(u16::MAX >> (16 - RULES_HISTORY_FAMILY_COUNT));
    pub const NONE: Self = Self(0);

    /// # Errors
    /// Rejects unknown family bits rather than treating them as supported.
    pub fn from_bits(bits: u16) -> Result<Self, HistoryError> {
        if bits & !Self::ALL.0 != 0 {
            return Err(HistoryError::Coverage);
        }
        Ok(Self(bits))
    }

    #[must_use]
    pub const fn bits(self) -> u16 {
        self.0
    }

    #[must_use]
    pub const fn supports(self, family: RulesHistoryFamily) -> bool {
        self.0 & (1 << family.index()) != 0
    }

    #[must_use]
    pub const fn coverage_for(self, family: RulesHistoryFamily) -> HistoryCoverage {
        if self.supports(family) {
            HistoryCoverage::Complete
        } else {
            HistoryCoverage::Unknown(HistoryUnknown::UnsupportedEvidence)
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum HistoryStart {
    Game,
    Turn,
    Unknown(HistoryUnknown),
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct HistoryFlowBaseline {
    pub flow: HistoryFlowHandle,
    pub turn: HistoryTurnHandle,
    pub players: Vec<PlayerId>,
    pub capabilities: HistoryCapabilities,
    pub start: HistoryStart,
}

impl HistoryFlowBaseline {
    pub(super) fn initial_coverage(&self) -> [HistoryCoverage; RULES_HISTORY_FAMILY_COUNT] {
        RulesHistoryFamily::ALL.map(|family| {
            if !self.capabilities.supports(family) {
                return HistoryCoverage::Unknown(HistoryUnknown::UnsupportedEvidence);
            }
            match self.start {
                HistoryStart::Game => HistoryCoverage::Complete,
                HistoryStart::Turn if family.span() == HistorySpan::Turn => {
                    HistoryCoverage::Complete
                }
                HistoryStart::Turn => HistoryCoverage::Unknown(HistoryUnknown::AbsentBaseline),
                HistoryStart::Unknown(reason) => HistoryCoverage::Unknown(reason),
            }
        })
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum HistoryRecord {
    FlowOpened(HistoryFlowBaseline),
    Observed(StreamHistoryObservation),
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct HistoryBatch {
    pub projection_epoch: u64,
    pub records: Vec<HistoryRecord>,
}

/// A cited recipient-history head. A producer must separately bind this head
/// to the accepted view, including pending boundaries and stable identities.
/// The existing knowledge cursor alone does not establish that binding.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct HistoryPosition {
    pub cursor: ObservationCursor,
    pub projection_epoch: u64,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum HistoryReconciliation {
    Complete,
    Partial,
}

//! Scoped reconstruction of compact rules-history families. The caller must
//! admit disclosure and stream-stable bindings before supplying records. This
//! module does not export a private journal or a second actionable view.

use std::collections::BTreeMap;
use std::sync::Arc;
use vizier_core::PlayerId;

use super::{CursorError, CursorUpdate, ObservationCursor, ObservationHeader};
use crate::state::{
    HistoryObservationError, HistoryObservationKind, HistorySpan, RULES_HISTORY_FAMILY_COUNT,
    RulesHistory, RulesHistoryFamily,
};

#[path = "recipient_history_types.rs"]
mod types;
pub use types::*;
#[path = "recipient_history_hash.rs"]
mod hash;
#[path = "recipient_history_validation.rs"]
mod validation;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum HistoryError {
    Cursor(CursorError),
    Epoch,
    Players,
    Bound,
    Flow,
    Turn,
    Reference,
    Coverage,
    Fact,
    Observation(HistoryObservationError),
    SummaryMismatch(RulesHistoryFamily),
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct HistoryFlowCheckpoint {
    pub baseline: HistoryFlowBaseline,
    pub coverage: [HistoryCoverage; RULES_HISTORY_FAMILY_COUNT],
    pub summary: StreamRulesHistory,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct HistoryCheckpoint {
    pub cursor: ObservationCursor,
    pub projection_epoch: u64,
    pub players: Vec<PlayerId>,
    pub flows: Vec<HistoryFlowCheckpoint>,
}

/// A copy-on-write summary, not a transcript. Unknown families contain no
/// synthesized facts; missing draws never acquire fake turn ordinals.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RulesHistoryFold {
    cursor: ObservationCursor,
    projection_epoch: u64,
    players: Arc<Vec<PlayerId>>,
    flows: Arc<BTreeMap<HistoryFlowHandle, HistoryFlowCheckpoint>>,
}

impl RulesHistoryFold {
    /// Checks a checkpoint before an owner clones or stages its bounded data.
    /// # Errors
    /// Rejects the same structural, scope and coverage errors as restoration.
    pub fn validate_checkpoint(checkpoint: &HistoryCheckpoint) -> Result<(), HistoryError> {
        validation::checkpoint(checkpoint)
    }
    /// Starts from separately admitted game/turn-start or incomplete baselines.
    /// Capability flags describe evidence the source actually supplies.
    ///
    /// # Errors
    /// Rejects invalid epochs, scopes, participants and duplicate/oversized flows.
    pub fn from_baselines(
        cursor: ObservationCursor,
        projection_epoch: u64,
        players: Vec<PlayerId>,
        baselines: Vec<HistoryFlowBaseline>,
    ) -> Result<Self, HistoryError> {
        if baselines.len() > MAX_HISTORY_FLOWS || players.len() > MAX_HISTORY_PLAYERS {
            return Err(HistoryError::Bound);
        }
        Self::restore(HistoryCheckpoint {
            cursor,
            projection_epoch,
            players,
            flows: baselines
                .into_iter()
                .map(|baseline| HistoryFlowCheckpoint {
                    coverage: baseline.initial_coverage(),
                    baseline,
                    summary: RulesHistory::default(),
                })
                .collect(),
        })
    }

    /// Restores an authenticated, recipient-permitted checkpoint. Validation
    /// checks structure and coverage consistency, not the source's truthfulness.
    ///
    /// # Errors
    /// Rejects malformed scope, bounds, references, lifetimes and summaries.
    pub fn restore(checkpoint: HistoryCheckpoint) -> Result<Self, HistoryError> {
        validation::checkpoint(&checkpoint)?;
        Ok(Self {
            cursor: checkpoint.cursor,
            projection_epoch: checkpoint.projection_epoch,
            players: Arc::new(checkpoint.players),
            flows: Arc::new(
                checkpoint
                    .flows
                    .into_iter()
                    .map(|flow| (flow.baseline.flow, flow))
                    .collect(),
            ),
        })
    }

    #[must_use]
    pub fn checkpoint(&self) -> HistoryCheckpoint {
        HistoryCheckpoint {
            cursor: self.cursor,
            projection_epoch: self.projection_epoch,
            players: (*self.players).clone(),
            flows: self.flows.values().cloned().collect(),
        }
    }

    #[must_use]
    pub const fn cursor(&self) -> ObservationCursor {
        self.cursor
    }

    #[must_use]
    pub fn players(&self) -> &[PlayerId] {
        &self.players
    }

    #[must_use]
    pub fn baseline_at(
        &self,
        position: HistoryPosition,
        flow: HistoryFlowHandle,
    ) -> Option<&HistoryFlowBaseline> {
        self.flow_at(position, flow).map(|flow| &flow.baseline)
    }

    #[must_use]
    pub fn position(&self) -> HistoryPosition {
        HistoryPosition {
            cursor: self.cursor,
            projection_epoch: self.projection_epoch,
        }
    }

    /// Exact coverage for the cited history head. View admission is separate.
    #[must_use]
    pub fn coverage_at(
        &self,
        position: HistoryPosition,
        flow: HistoryFlowHandle,
    ) -> Option<&[HistoryCoverage; RULES_HISTORY_FAMILY_COUNT]> {
        self.flow_at(position, flow).map(|flow| &flow.coverage)
    }

    /// An empty iterator means known zero; `None` means unknown or wrong scope.
    #[must_use]
    pub fn facts_at(
        &self,
        position: HistoryPosition,
        flow: HistoryFlowHandle,
        family: RulesHistoryFamily,
    ) -> Option<impl Iterator<Item = &StreamHistoryFact>> {
        let flow = self.flow_at(position, flow)?;
        if flow.coverage[family.index()] != HistoryCoverage::Complete {
            return None;
        }
        Some(
            flow.summary
                .facts
                .iter()
                .filter(move |fact| fact.kind.family() == family),
        )
    }

    /// All six compact families, only when each has exact coverage. Activation
    /// markers and delayed-effect provenance remain separate contracts.
    #[must_use]
    pub fn complete_summary_at(
        &self,
        position: HistoryPosition,
        flow: HistoryFlowHandle,
    ) -> Option<&StreamRulesHistory> {
        let flow = self.flow_at(position, flow)?;
        flow.coverage
            .iter()
            .all(|coverage| *coverage == HistoryCoverage::Complete)
            .then_some(&flow.summary)
    }

    fn flow_at(
        &self,
        position: HistoryPosition,
        flow: HistoryFlowHandle,
    ) -> Option<&HistoryFlowCheckpoint> {
        (position == self.position())
            .then(|| self.flows.get(&flow))
            .flatten()
    }

    /// Applies a bounded, permitted payload and its canonical receipt. A gap
    /// leaves the old-position summary intact; it cannot serve the missing
    /// position. Rebootstrap without a baseline preserves unknown coverage.
    ///
    /// # Errors
    /// Rejects integrity, ordering and semantic errors without advancing any part.
    pub fn apply_batch(
        &mut self,
        header: ObservationHeader,
        batch: &HistoryBatch,
    ) -> Result<bool, HistoryError> {
        validation::batch_bound(batch)?;
        if batch.projection_epoch != self.projection_epoch {
            return Err(HistoryError::Epoch);
        }
        let update = self
            .cursor
            .check_payload(header, batch)
            .map_err(HistoryError::Cursor)?;
        let CursorUpdate::Next(cursor) = update else {
            return Ok(false);
        };
        let mut next = self.clone();
        for record in &batch.records {
            match record {
                HistoryRecord::FlowOpened(baseline) => {
                    validation::baseline(baseline, &next.players)?;
                    if next.flows.contains_key(&baseline.flow)
                        || next.flows.len() == MAX_HISTORY_FLOWS
                    {
                        return Err(HistoryError::Flow);
                    }
                    Arc::make_mut(&mut next.flows).insert(
                        baseline.flow,
                        HistoryFlowCheckpoint {
                            baseline: baseline.clone(),
                            coverage: baseline.initial_coverage(),
                            summary: RulesHistory::default(),
                        },
                    );
                }
                HistoryRecord::Observed(observation) => next.observe(observation)?,
            }
        }
        if next
            .flows
            .values()
            .map(|flow| flow.summary.facts.len())
            .sum::<usize>()
            > MAX_HISTORY_FACTS
        {
            return Err(HistoryError::Bound);
        }
        next.cursor = cursor;
        *self = next;
        Ok(true)
    }

    fn observe(&mut self, observation: &StreamHistoryObservation) -> Result<(), HistoryError> {
        let flow = Arc::make_mut(&mut self.flows)
            .get_mut(&observation.flow)
            .ok_or(HistoryError::Flow)?;
        validation::observation(observation, &flow.baseline.players)?;
        if let HistoryObservationKind::TurnBegan { ending, .. } = observation.kind {
            if ending != flow.baseline.turn || observation.turn <= ending {
                return Err(HistoryError::Turn);
            }
            flow.baseline.turn = observation.turn;
            for family in RulesHistoryFamily::ALL {
                if family.span() == HistorySpan::Turn {
                    flow.coverage[family.index()] = flow.baseline.capabilities.coverage_for(family);
                }
            }
        } else if observation.turn != flow.baseline.turn {
            return Err(HistoryError::Turn);
        }
        let missing_draws = matches!(observation.kind, HistoryObservationKind::CardsDrawn { .. })
            && flow.coverage[RulesHistoryFamily::Drew.index()] != HistoryCoverage::Complete;
        if !missing_draws {
            flow.summary
                .observe(observation)
                .map_err(HistoryError::Observation)?;
        }
        if flow
            .coverage
            .iter()
            .any(|coverage| *coverage != HistoryCoverage::Complete)
        {
            flow.summary.facts.retain(|fact| {
                flow.coverage[fact.kind.family().index()] == HistoryCoverage::Complete
            });
        }
        if flow.summary.facts.len() > MAX_HISTORY_FACTS {
            return Err(HistoryError::Bound);
        }
        Ok(())
    }

    /// Checks supplied summaries against covered evidence as multisets. Unknown
    /// families stay unknown; this never replaces the reconstructed evidence.
    ///
    /// # Errors
    /// Rejects wrong positions, malformed facts and any covered-family mismatch.
    pub fn reconcile(
        &self,
        position: HistoryPosition,
        flow: HistoryFlowHandle,
        facts: &[StreamHistoryFact],
    ) -> Result<HistoryReconciliation, HistoryError> {
        let kept = self
            .flow_at(position, flow)
            .ok_or(HistoryError::Cursor(CursorError::ScopeMismatch))?;
        validation::facts(facts, &kept.baseline)?;
        let mut complete = true;
        for family in RulesHistoryFamily::ALL {
            if kept.coverage[family.index()] == HistoryCoverage::Complete {
                let evidence = kept.summary.facts.to_vec();
                let agrees = if family == RulesHistoryFamily::Moved {
                    hash::moves_agree(&evidence, facts)
                } else {
                    hash::family_digest(&evidence, family) == hash::family_digest(facts, family)
                };
                if !agrees {
                    return Err(HistoryError::SummaryMismatch(family));
                }
            } else {
                complete = false;
            }
        }
        Ok(if complete {
            HistoryReconciliation::Complete
        } else {
            HistoryReconciliation::Partial
        })
    }
}

impl HistoryBatch {
    /// Validates record bounds and returns the number of nested evidence slots.
    /// # Errors
    /// Rejects oversized records, draw occurrences or baseline participants.
    pub fn evidence_units(&self) -> Result<usize, HistoryError> {
        validation::batch_units(self)
    }
}

#[cfg(test)]
#[path = "recipient_history_tests.rs"]
mod tests;

//! Lookup-only bridge from primitive stream anchors to one graph export.
//! No native identities escape, and no summary supplies new stream bindings.

use std::collections::{BTreeMap, BTreeSet};
use std::sync::Arc;

use crate::recipient::history::{
    HistoryFlowHandle, HistoryPosition, HistoryReference, HistorySnapshotHandle, HistoryTurnHandle,
    MAX_HISTORY_FACTS, RulesHistoryFold, StreamHistoryFact, StreamRulesHistory,
};
use crate::state::{LastKnownId, TurnId};
use crate::{
    HistorySourceError, MagicEngine, RecipientHistoryBindings, SemanticHistoryFact,
    SemanticObjectReference, SemanticReferenceGraph, SemanticSnapshotHandle, SemanticTurn,
};

/// Native export's recipient-only binding metadata. It belongs to its containing
/// `PlayerView`, never to a second projection. Wire admission is not implemented
/// by this native bridge; do not carry it across an unrelated view boundary.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RecipientHistoryRebind {
    position: HistoryPosition,
    flow: HistoryFlowHandle,
    turns: Arc<BTreeMap<SemanticTurn, HistoryTurnHandle>>,
    snapshots: Arc<BTreeMap<SemanticSnapshotHandle, HistorySnapshotHandle>>,
    stream_turns: Arc<BTreeMap<HistoryTurnHandle, SemanticTurn>>,
    stream_snapshots: Arc<BTreeMap<HistorySnapshotHandle, SemanticSnapshotHandle>>,
    live: Arc<BTreeSet<u64>>,
}

/// Portable recipient-only bindings. Restore against the containing graph;
/// these values neither authenticate evidence nor identify native objects.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RecipientHistoryRebindRecord {
    pub position: HistoryPosition,
    pub flow: HistoryFlowHandle,
    pub turns: BTreeMap<SemanticTurn, HistoryTurnHandle>,
    pub snapshots: BTreeMap<SemanticSnapshotHandle, HistorySnapshotHandle>,
}

impl RecipientHistoryRebind {
    pub(in crate::game) fn from_export(
        engine: &MagicEngine,
        source: &RecipientHistoryBindings,
        turns: &BTreeMap<TurnId, SemanticTurn>,
        snapshots: &BTreeMap<LastKnownId, SemanticSnapshotHandle>,
        graph: &SemanticReferenceGraph,
        position: HistoryPosition,
    ) -> Result<Self, HistorySourceError> {
        source.check_position(position)?;
        let flow = engine.active_flow_id();
        let flow_handle = source
            .flow(flow)
            .ok_or(HistorySourceError::UnknownBinding)?;
        Self::restore(
            RecipientHistoryRebindRecord {
                position,
                flow: flow_handle,
                turns: turns
                    .iter()
                    .filter_map(|(native, local)| {
                        source.turn(flow, *native).map(|stable| (*local, stable))
                    })
                    .collect(),
                snapshots: snapshots
                    .iter()
                    .filter_map(|(native, local)| {
                        source.snapshot(*native).map(|stable| (*local, stable))
                    })
                    .collect(),
            },
            graph,
        )
    }

    /// Restore lookup-only mappings within this one graph's namespaces.
    /// The containing view owner must also admit scope, evidence and delivery.
    /// # Errors
    /// Rejects foreign scope, unknown/zero anchors, bounds and alias mappings.
    pub fn restore(
        record: RecipientHistoryRebindRecord,
        graph: &SemanticReferenceGraph,
    ) -> Result<Self, HistorySourceError> {
        let scope = record.position.cursor.record().scope;
        if scope.recipient != graph.viewer || scope.content != graph.cardpack_hash {
            return Err(HistorySourceError::Scope);
        }
        if record.position.projection_epoch == 0 {
            return Err(HistorySourceError::Epoch);
        }
        if record.flow.0 == 0
            || record.turns.len() > MAX_HISTORY_FACTS
            || record.snapshots.len() > MAX_HISTORY_FACTS
        {
            return Err(HistorySourceError::Bound);
        }
        let known_turns = graph.history.turns.iter().copied().collect::<BTreeSet<_>>();
        let known_snapshots = graph
            .snapshots
            .iter()
            .map(|row| row.handle)
            .collect::<BTreeSet<_>>();
        let stream_turns = Arc::new(
            record
                .turns
                .iter()
                .map(|(local, stable)| (*stable, *local))
                .collect::<BTreeMap<_, _>>(),
        );
        let stream_snapshots = Arc::new(
            record
                .snapshots
                .iter()
                .map(|(local, stable)| (*stable, *local))
                .collect::<BTreeMap<_, _>>(),
        );
        if record
            .turns
            .iter()
            .any(|(local, stable)| local.0 == 0 || stable.0 == 0 || !known_turns.contains(local))
            || record.snapshots.iter().any(|(local, stable)| {
                local.0 == 0 || stable.0 == 0 || !known_snapshots.contains(local)
            })
            || stream_turns.len() != record.turns.len()
            || stream_snapshots.len() != record.snapshots.len()
        {
            return Err(HistorySourceError::UnknownBinding);
        }
        let chronological = graph
            .history
            .turns
            .iter()
            .filter_map(|local| record.turns.get(local))
            .collect::<Vec<_>>();
        if chronological.windows(2).any(|pair| pair[0] >= pair[1]) {
            return Err(HistorySourceError::UnknownBinding);
        }
        let result = Self {
            position: record.position,
            flow: record.flow,
            turns: Arc::new(record.turns),
            snapshots: Arc::new(record.snapshots),
            stream_turns,
            stream_snapshots,
            live: Arc::new(
                graph
                    .battlefield
                    .iter()
                    .map(|row| row.handle.0)
                    .chain(graph.stack.iter().map(|row| row.object.0))
                    .chain(
                        graph
                            .zones
                            .iter()
                            .flat_map(|zone| zone.cards.iter().map(|row| row.handle.0)),
                    )
                    .chain(graph.recipient_hand.iter().map(|row| row.handle.0))
                    .chain(graph.visible_other_hands.iter().map(|row| row.handle.0))
                    .chain(graph.visible_library.iter().map(|row| row.handle.0))
                    .chain(graph.revealed_draw.iter().map(|row| row.handle.0))
                    .chain(graph.prior_revealed_draws.iter().map(|row| row.handle.0))
                    .collect(),
            ),
        };
        if !result.turns.contains_key(&graph.history.current_turn) {
            return Err(HistorySourceError::UnknownBinding);
        }
        // Reconcile later, after the primitive fold. These checks only require
        // already admitted anchors; they never allocate evidence from facts.
        result.to_stream(&graph.rules_history)?;
        Ok(result)
    }

    #[must_use]
    pub fn record(&self) -> RecipientHistoryRebindRecord {
        RecipientHistoryRebindRecord {
            position: self.position,
            flow: self.flow,
            turns: (*self.turns).clone(),
            snapshots: (*self.snapshots).clone(),
        }
    }

    #[must_use]
    pub fn stream_turn(&self, local: SemanticTurn) -> Option<HistoryTurnHandle> {
        self.turns.get(&local).copied()
    }

    #[must_use]
    pub const fn flow(&self) -> HistoryFlowHandle {
        self.flow
    }

    /// The history component's head, independently bound from knowledge.
    #[must_use]
    pub const fn position(&self) -> HistoryPosition {
        self.position
    }

    /// Recover only from complete primitive coverage at this export's head.
    /// The caller must admit this head at the same engine/transport boundary.
    ///
    /// # Errors
    /// Rejects another head, scope or epoch, incomplete coverage, and anchors
    /// that do not belong to the containing graph.
    pub fn from_fold(
        &self,
        fold: &RulesHistoryFold,
    ) -> Result<Vec<SemanticHistoryFact>, HistorySourceError> {
        let position = fold.position();
        self.check_position(position)?;
        let summary = fold
            .complete_summary_at(position, self.flow)
            .ok_or(HistorySourceError::Coverage)?;
        self.from_stream(position, summary)
    }

    /// Binds the graph's optional explicit summary for independent reconciliation.
    ///
    /// # Errors
    /// Rejects unobserved anchors, unbound live identities or oversized input.
    pub fn to_stream(
        &self,
        facts: &[SemanticHistoryFact],
    ) -> Result<Vec<StreamHistoryFact>, HistorySourceError> {
        if facts.len() > MAX_HISTORY_FACTS {
            return Err(HistorySourceError::Bound);
        }
        facts
            .iter()
            .map(|fact| {
                fact.try_map(
                    |reference| match reference {
                        SemanticObjectReference::Present(handle)
                            if self.live.contains(&handle.0) =>
                        {
                            Ok(HistoryReference::Present(handle.0))
                        }
                        SemanticObjectReference::Snapshot(handle) => self
                            .snapshots
                            .get(handle)
                            .copied()
                            .map(HistoryReference::Snapshot)
                            .ok_or(HistorySourceError::UnknownBinding),
                        SemanticObjectReference::Present(_) => {
                            Err(HistorySourceError::UnknownBinding)
                        }
                    },
                    |turn| {
                        self.turns
                            .get(turn)
                            .copied()
                            .ok_or(HistorySourceError::UnknownBinding)
                    },
                    |()| Ok(self.flow),
                )
            })
            .collect()
    }

    /// Uses an independently folded summary when this graph omits its facts.
    /// No transcript, native state or expected summary is read here.
    ///
    /// # Errors
    /// Rejects another head, facts from another flow, or unavailable exact-
    /// incarnation anchors. This trusted-summary port does not establish
    /// primitive coverage; consumers should use `from_fold` for recovery.
    pub fn from_stream(
        &self,
        position: HistoryPosition,
        summary: &StreamRulesHistory,
    ) -> Result<Vec<SemanticHistoryFact>, HistorySourceError> {
        self.check_position(position)?;
        if summary.facts.len() > MAX_HISTORY_FACTS {
            return Err(HistorySourceError::Bound);
        }
        summary
            .facts
            .iter()
            .map(|fact| {
                fact.try_map(
                    |reference| match reference {
                        HistoryReference::Present(handle) if self.live.contains(handle) => Ok(
                            SemanticObjectReference::Present(crate::AnalysisHandle(*handle)),
                        ),
                        HistoryReference::Snapshot(handle) => self
                            .stream_snapshots
                            .get(handle)
                            .copied()
                            .map(SemanticObjectReference::Snapshot)
                            .ok_or(HistorySourceError::UnknownBinding),
                        HistoryReference::Present(_) => Err(HistorySourceError::UnknownBinding),
                    },
                    |turn| {
                        self.stream_turns
                            .get(turn)
                            .copied()
                            .ok_or(HistorySourceError::UnknownBinding)
                    },
                    |flow| {
                        (*flow == self.flow)
                            .then_some(())
                            .ok_or(HistorySourceError::UnsupportedFlow)
                    },
                )
            })
            .collect()
    }

    fn check_position(&self, position: HistoryPosition) -> Result<(), HistorySourceError> {
        if position.projection_epoch != self.position.projection_epoch {
            return Err(HistorySourceError::Epoch);
        }
        let cursor = position.cursor.record();
        let accepted = self.position.cursor.record();
        if cursor.scope != accepted.scope {
            return Err(HistorySourceError::Scope);
        }
        if cursor.head != accepted.head {
            return Err(HistorySourceError::Position);
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::recipient::{CURSOR_SCHEMA, ObservationCursor, Position, StreamScope};
    use vizier_core::{Hash256, PlayerId};

    #[test]
    fn clones_share_both_mapping_directions_and_live_handles() {
        let cursor = ObservationCursor::new(
            StreamScope {
                session: [1; 16],
                recipient: PlayerId(1),
                rules: Hash256::ZERO,
                content: Hash256::ZERO,
                schema: CURSOR_SCHEMA,
            },
            Position {
                sequence: 0,
                digest: Hash256::ZERO,
            },
        )
        .unwrap();
        let bridge = RecipientHistoryRebind {
            position: HistoryPosition {
                cursor,
                projection_epoch: 7,
            },
            flow: HistoryFlowHandle(1),
            turns: Arc::new(BTreeMap::from([(SemanticTurn(1), HistoryTurnHandle(2))])),
            snapshots: Arc::new(BTreeMap::new()),
            stream_turns: Arc::new(BTreeMap::from([(HistoryTurnHandle(2), SemanticTurn(1))])),
            stream_snapshots: Arc::new(BTreeMap::new()),
            live: Arc::new(BTreeSet::from([3])),
        };
        let child = bridge.clone();
        assert!(Arc::ptr_eq(&bridge.turns, &child.turns));
        assert!(Arc::ptr_eq(&bridge.snapshots, &child.snapshots));
        assert!(Arc::ptr_eq(&bridge.stream_turns, &child.stream_turns));
        assert!(Arc::ptr_eq(
            &bridge.stream_snapshots,
            &child.stream_snapshots
        ));
        assert!(Arc::ptr_eq(&bridge.live, &child.live));
        assert_eq!(
            child.stream_turn(SemanticTurn(1)),
            Some(HistoryTurnHandle(2))
        );
    }
}

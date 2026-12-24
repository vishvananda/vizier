//! Recipient-permitted native primitive replay. Summaries enter only the
//! assertion after folding. No graph-local token is treated as stream-stable.

use crate::recipient::history::{
    HistoryBatch, HistoryReconciliation, HistoryRecord, HistoryReference, HistoryStart,
    RulesHistoryFold,
};
use crate::recipient::{ObservationCursor, ObservationHeader, Position, StreamScope};
use crate::state::{
    CommittedBatch, CommittedEvent, HistoryFactKind, MagicEventKind, MagicState, ObjectReference,
    RulesHistory,
};
use crate::{MagicEngine, RecipientHistoryBindings, RecipientHistoryPublisher, ViewerProjection};
use vizier_core::{Hash256, PlayerId};

pub(super) struct RecipientReplay {
    engine: MagicEngine,
    projection: ViewerProjection,
    bindings: RecipientHistoryBindings,
    fold: RulesHistoryFold,
    records: Vec<HistoryRecord>,
    batch_capture: Option<(RecipientHistoryBindings, HistoryBatch)>,
    publisher: RecipientHistoryPublisher,
    pending_batch: Option<CommittedBatch>,
}

impl RecipientReplay {
    pub(super) fn new(engine: &MagicEngine, baseline: &MagicState, viewer: PlayerId) -> Self {
        let mut engine = engine.clone();
        engine.state = baseline.clone();
        engine.batches.clear();
        let mut projection = ViewerProjection::for_player_view(viewer, 7);
        let _ = engine.project_with(&mut projection);
        let mut bindings = RecipientHistoryBindings::new(&engine, &projection).unwrap();
        // The fixture establishes an empty complete six-family baseline. This
        // claim is not inferred for arbitrary first snapshots in a live game.
        let baseline = bindings
            .baseline(&engine, &projection, HistoryStart::Game)
            .unwrap();
        let cursor = ObservationCursor::new(
            StreamScope {
                session: engine.match_id().0,
                recipient: viewer,
                rules: engine.card_pack().ruleset().hash(),
                content: engine.card_pack().canonical_hash(),
                schema: 1,
            },
            Position {
                sequence: 0,
                digest: Hash256::ZERO,
            },
        )
        .unwrap();
        let fold = RulesHistoryFold::from_baselines(
            cursor,
            projection.epoch(),
            baseline.players.clone(),
            vec![baseline],
        )
        .unwrap();
        let publisher =
            RecipientHistoryPublisher::new(&engine, &projection, bindings.clone(), fold.clone())
                .unwrap();
        Self {
            engine,
            projection,
            bindings,
            fold,
            records: Vec::new(),
            batch_capture: None,
            publisher,
            pending_batch: None,
        }
    }

    pub(super) fn capture_batch(&mut self, batch: &CommittedBatch) {
        let mut bindings = self.bindings.clone();
        let mut projection = self.projection.clone();
        let captured = bindings
            .capture_committed_batch(&self.engine, &mut projection, batch)
            .expect("production committed-batch capture");
        self.batch_capture = Some((bindings, captured));
        self.pending_batch = Some(batch.clone());
    }

    pub(super) fn capture(&mut self, state: &MagicState, events: &[CommittedEvent], index: usize) {
        self.engine.state = state.clone();
        let batch = if matches!(
            events[index].kind,
            MagicEventKind::RulesHistoryChanged { .. }
                | MagicEventKind::RulesHistoryAppended { .. }
        ) {
            self.bindings
                .capture_marker(&self.engine, &mut self.projection, events, index)
        } else {
            self.bindings
                .capture_departures(&self.engine, &self.projection, &events[index].kind)
        }
        .expect("recipient disclosure and source bindings");
        self.records.extend(batch.records);
    }

    pub(super) fn commit(&mut self, state: &MagicState, expected: &RulesHistory) {
        self.engine.state = state.clone();
        let batch = HistoryBatch {
            projection_epoch: self.projection.epoch(),
            records: std::mem::take(&mut self.records),
        };
        let (bindings, captured) = self.batch_capture.take().expect("production batch capture");
        assert_eq!(
            captured, batch,
            "batch adapter preserves primitive occurrence order"
        );
        assert_eq!(
            bindings, self.bindings,
            "batch adapter preserves source bindings"
        );
        let cursor = self.fold.cursor().record();
        let header = ObservationHeader::for_payload(cursor.scope, cursor.head, &batch).unwrap();
        if !batch.records.is_empty() {
            self.fold.apply_batch(header, &batch).unwrap();
        }
        // Production publisher retains its own pre-batch state and has only
        // this next native tail available, not the match's complete journal.
        self.engine.batches = vec![self.pending_batch.take().unwrap()];
        let mut published_projection = self.projection.clone();
        let receipts = self
            .publisher
            .capture_to(&self.engine, &mut published_projection)
            .unwrap();
        assert_eq!(receipts.len(), usize::from(!batch.records.is_empty()));
        if let Some(receipt) = receipts.first() {
            assert_eq!(receipt.header, header);
            assert_eq!(receipt.batch, batch);
        }
        assert_eq!(self.publisher.fold(), &self.fold);
        assert_eq!(self.publisher.bindings(), &self.bindings);
        let viewer = self.projection.viewer();
        let current_flow = self.engine.active_flow_id();
        let facts = expected
            .facts
            .iter()
            .filter_map(|fact| {
                let mut known = fact.map_known(
                    |reference| match reference {
                        ObjectReference::Live(object) => self
                            .projection
                            .issued_handle(*object)
                            .map(HistoryReference::Present),
                        ObjectReference::LastKnown(id) => {
                            self.engine.recipient_retained_state(viewer, *id)?;
                            Some(HistoryReference::Snapshot(
                                self.bindings
                                    .snapshot(*id)
                                    .expect("permitted snapshot observed in primitive evidence"),
                            ))
                        }
                    },
                    |turn| Some(self.bindings.turn(fact.flow, *turn).expect("observed turn")),
                    |flow| Some(self.bindings.flow(*flow).expect("observed flow")),
                )?;
                if let HistoryFactKind::Drew { player, card, .. } = &mut known.kind
                    && *player != viewer
                {
                    *card = None;
                }
                Some(known)
            })
            .collect::<Vec<_>>();
        let flow = self.bindings.flow(current_flow).unwrap();
        assert_eq!(
            self.fold.reconcile(self.fold.position(), flow, &facts),
            Ok(HistoryReconciliation::Complete)
        );
        let before = self.bindings.clone();
        let view = self.engine.project_with(&mut self.projection);
        assert_eq!(
            self.bindings, before,
            "a new view cannot renumber stream anchors"
        );
        // Current identities come from the same projection drawn by the UI.
        for fact in &*self
            .fold
            .complete_summary_at(self.fold.position(), flow)
            .unwrap()
            .facts
        {
            if let HistoryFactKind::Drew {
                player,
                card: Some(HistoryReference::Present(handle)),
                ..
            } = fact.kind
            {
                assert_eq!(player, viewer);
                assert!(
                    view.players
                        .iter()
                        .find(|player| player.id == viewer)
                        .unwrap()
                        .hand
                        .iter()
                        .any(|card| card.handle == handle)
                );
            }
        }
        self.check_graph_rebind();
    }

    fn check_graph_rebind(&mut self) {
        let before = self.bindings.clone();
        let player_view = self
            .engine
            .player_view_with_history(
                &mut self.projection,
                self.fold.cursor(),
                |player, kind| {
                    Some(crate::SemanticLocation {
                        region: crate::SemanticRegionHandle(
                            u64::from(player.0) * 10 + kind as u64 + 1,
                        ),
                        container: None,
                    })
                },
                &self.bindings,
                self.fold.position(),
            )
            .unwrap_or_else(|error| {
                panic!(
                    "single-view history namespace bridge: viewer {:?}, revision {:?}: {error:?}",
                    self.projection.viewer(),
                    self.engine.state.revision
                )
            });
        assert_eq!(self.bindings, before, "export cannot fabricate evidence");
        let bridge = player_view.history_rebind().unwrap();
        let mut graph = player_view.recipient().graph().clone();
        let explicit = bridge.to_stream(&graph.rules_history).unwrap();
        assert_eq!(
            self.fold
                .reconcile(self.fold.position(), bridge.flow(), &explicit),
            Ok(HistoryReconciliation::Complete)
        );
        let expected = std::mem::take(&mut graph.rules_history);
        // Input now has no exported facts. Recover only from the primitive fold,
        // using lookup-only mappings captured during this same graph export.
        graph.rules_history = bridge.from_fold(&self.fold).unwrap();
        let rebound = bridge.to_stream(&graph.rules_history).unwrap();
        assert_eq!(
            self.fold
                .reconcile(self.fold.position(), bridge.flow(), &rebound),
            Ok(HistoryReconciliation::Complete)
        );
        assert_eq!(graph.rules_history.len(), expected.len());
        let mut remaining = expected;
        for fact in graph.rules_history {
            let index = remaining
                .iter()
                .position(|expected| *expected == fact)
                .expect("each independently reconstructed graph fact");
            remaining.remove(index);
        }
        self.check_native_checkpoint();
    }

    // This exercises trusted checkpoint installation, not primitive replay:
    // the replay assertions above remain independent of native summary seeds.
    fn check_native_checkpoint(&self) {
        let mut projection = ViewerProjection::for_player_view(self.projection.viewer(), 19);
        let source =
            RecipientHistoryPublisher::from_native_checkpoint(&self.engine, &mut projection)
                .expect("trusted compact checkpoint for either recipient");
        let view = self
            .engine
            .player_view_with_history(
                &mut projection,
                source.fold().cursor(),
                |player, kind| {
                    Some(crate::SemanticLocation {
                        region: crate::SemanticRegionHandle(
                            u64::from(player.0) * 10 + kind as u64 + 1,
                        ),
                        container: None,
                    })
                },
                source.bindings(),
                source.fold().position(),
            )
            .expect("checkpoint binds the complete current graph");
        let bridge = view.history_rebind().unwrap();
        let facts = bridge
            .to_stream(&view.recipient().graph().rules_history)
            .unwrap();
        assert_eq!(
            source
                .fold()
                .reconcile(source.fold().position(), bridge.flow(), &facts),
            Ok(HistoryReconciliation::Complete)
        );
        assert_eq!(source.fold().cursor().record().head.sequence, 0);
    }
}

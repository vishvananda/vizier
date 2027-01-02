//! Match-owned remembered observations. One compact native replay evaluates
//! disclosure for all recipients; neither journals nor rollout nodes own it.

use std::collections::{BTreeMap, BTreeSet};

use super::recipient_committed_replay::{CommittedReplay, capture_engine};
use super::{MagicEngine, RecipientStreamError};
use crate::recipient::knowledge_batch::{BatchError, KnowledgeBatch, RecipientKnowledge};
use crate::recipient::{
    CURSOR_SCHEMA, ObservationCursor, ObservationHeader, Position, StreamScope,
};
use crate::state::{CommittedBatch, ZoneKind};
use crate::{SemanticLocation, SemanticRegionHandle};
use vizier_core::{Hash256, PlayerId};

const MAX_CAPTURE_BATCHES: usize = 1024;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum KnowledgeSourceError {
    Scope,
    Position,
    Bound,
    Stream(RecipientStreamError),
    Fold(BatchError),
}

/// Private source owner for one match. Persist `folds`, not the scratch replay;
/// restoring against the same native checkpoint starts at that checkpoint.
#[derive(Clone)]
pub struct RecipientKnowledgePublisher {
    replay: MagicEngine,
    folds: BTreeMap<PlayerId, RecipientKnowledge>,
}

impl RecipientKnowledgePublisher {
    /// Starts at current rights. A mid-game bootstrap retains the export's
    /// absent-memory marker; it never claims to have seen earlier observations.
    /// # Errors
    /// Rejects unsupported hidden-zone topology, scope or knowledge bounds.
    pub fn new(engine: &MagicEngine) -> Result<Self, KnowledgeSourceError> {
        let mut folds = Vec::new();
        for player in engine.players() {
            let pack = engine.card_pack();
            let cursor = ObservationCursor::new(
                StreamScope {
                    session: engine.match_id().0,
                    recipient: player,
                    rules: pack.ruleset().hash(),
                    content: pack.canonical_hash(),
                    schema: CURSOR_SCHEMA,
                },
                Position {
                    sequence: 0,
                    digest: Hash256::ZERO,
                },
            )
            .map_err(|_| KnowledgeSourceError::Scope)?;
            folds.push(
                engine
                    .recipient_knowledge_export(player, cursor, Self::location)
                    .map_err(KnowledgeSourceError::Stream)?,
            );
        }
        Self::restore(engine, folds)
    }

    /// Restores trusted private memory without retaining or replaying a journal.
    /// # Errors
    /// Rejects duplicate/foreign recipients, counts, bindings or current rights
    /// not covered by memory. This is not external transcript authentication.
    pub fn restore(
        engine: &MagicEngine,
        folds: impl IntoIterator<Item = RecipientKnowledge>,
    ) -> Result<Self, KnowledgeSourceError> {
        let mut restored = Self {
            replay: capture_engine(engine),
            folds: BTreeMap::new(),
        };
        for fold in folds {
            let recipient = fold.cursor().record().scope.recipient;
            if restored.folds.insert(recipient, fold).is_some() {
                return Err(KnowledgeSourceError::Scope);
            }
        }
        restored.validate_current(engine)?;
        Ok(restored)
    }

    /// Stable role-based bindings, independent of connection object handles.
    #[must_use]
    pub fn location(player: PlayerId, kind: ZoneKind) -> Option<SemanticLocation> {
        Some(SemanticLocation {
            region: SemanticRegionHandle(u64::from(player.0) * 10 + kind as u64 + 1),
            container: None,
        })
    }

    pub fn folds(&self) -> impl Iterator<Item = &RecipientKnowledge> {
        self.folds.values()
    }

    #[must_use]
    pub fn knowledge(&self, viewer: PlayerId) -> Option<&RecipientKnowledge> {
        self.folds.get(&viewer)
    }

    /// Cheap fence against the committed source cursor, not pending UI state.
    #[must_use]
    pub fn is_current(&self, engine: &MagicEngine) -> bool {
        self.replay.match_id() == engine.match_id()
            && self.replay.state.revision == engine.state.revision
            && self.replay.state.next_event == engine.state.next_event
            && self.replay.state.event_chain_hash == engine.state.event_chain_hash
    }

    /// Advances only the contiguous committed tail, atomically for all seats.
    /// Empty recipient payloads do not advance observation cursors. Native
    /// private command/event counts therefore do not become recipient clocks.
    /// # Errors
    /// Rejects gaps, changed active games, source bounds, invalid replay or
    /// unsupported observations. Failure retains the original source and folds.
    pub fn capture_to(&mut self, engine: &MagicEngine) -> Result<(), KnowledgeSourceError> {
        if self.is_current(engine) {
            return Ok(());
        }
        let revision = self.replay.state.revision;
        let batches = engine.batches();
        let start = batches.partition_point(|batch| batch.revision <= revision);
        if batches.len() - start > MAX_CAPTURE_BATCHES {
            return Err(KnowledgeSourceError::Bound);
        }
        let mut staged = self.clone();
        for batch in &batches[start..] {
            staged.capture_batch(batch)?;
        }
        if staged.replay.match_id() != engine.match_id()
            || staged.replay.state.revision != engine.state.revision
            || staged.replay.state.canonical_hash() != engine.state.canonical_hash()
        {
            return Err(KnowledgeSourceError::Position);
        }
        staged.validate_current(engine)?;
        // Evidence replay has proved the native final state. Keep the host's
        // shared committed sections rather than a second replayed copy.
        staged.replay = capture_engine(engine);
        *self = staged;
        Ok(())
    }

    fn capture_batch(&mut self, batch: &CommittedBatch) -> Result<(), KnowledgeSourceError> {
        let mut replay = CommittedReplay::new(&self.replay, batch)
            .map_err(|_| KnowledgeSourceError::Position)?;
        let mut records = self
            .folds
            .keys()
            .map(|player| (*player, Vec::new()))
            .collect::<BTreeMap<_, _>>();
        let mut memories = self.folds.clone();
        for event in &batch.events {
            let before = replay.engine().library_sizes();
            let departures = records
                .keys()
                .map(|viewer| {
                    (
                        *viewer,
                        super::recipient_knowledge_stream::transfer_departures(
                            replay.engine(),
                            *viewer,
                            &event.kind,
                        ),
                    )
                })
                .collect::<BTreeMap<_, _>>();
            let remembered = memories
                .iter()
                .map(|(viewer, memory)| {
                    (
                        *viewer,
                        super::recipient_knowledge_stream::remembered_transfers(
                            replay.engine(),
                            &event.kind,
                            memory,
                            &departures[viewer],
                        ),
                    )
                })
                .collect::<BTreeMap<_, _>>();
            replay
                .advance(event)
                .map_err(|_| KnowledgeSourceError::Position)?;
            for (viewer, records) in &mut records {
                let start = records.len();
                replay
                    .engine()
                    .redact_event(
                        *viewer,
                        &event.kind,
                        &before,
                        &BTreeSet::new(),
                        &departures[viewer],
                        records,
                    )
                    .map_err(KnowledgeSourceError::Stream)?;
                records.extend_from_slice(&remembered[viewer]);
                memories
                    .get_mut(viewer)
                    .ok_or(KnowledgeSourceError::Scope)?
                    .apply_changes(&records[start..])
                    .map_err(KnowledgeSourceError::Fold)?;
                if records.len() > crate::recipient::history::MAX_HISTORY_RECORDS {
                    return Err(KnowledgeSourceError::Bound);
                }
            }
        }
        for (viewer, records) in &mut records {
            let memory = memories.get(viewer).ok_or(KnowledgeSourceError::Scope)?;
            let current = replay
                .engine()
                .recipient_knowledge_export(*viewer, *memory.cursor(), Self::location)
                .map_err(KnowledgeSourceError::Stream)?;
            records.extend(memory.still_shown(&current));
            if records.len() > crate::recipient::history::MAX_HISTORY_RECORDS {
                return Err(KnowledgeSourceError::Bound);
            }
        }
        let next = replay
            .finish()
            .map_err(|_| KnowledgeSourceError::Position)?;
        for (viewer, records) in records {
            if records.is_empty() {
                continue;
            }
            let fold = self
                .folds
                .get_mut(&viewer)
                .ok_or(KnowledgeSourceError::Scope)?;
            let records = KnowledgeBatch(records);
            let cursor = fold.cursor().record();
            let header = ObservationHeader::for_payload(cursor.scope, cursor.head, &records)
                .map_err(|_| KnowledgeSourceError::Position)?;
            fold.apply_batch(header, &records)
                .map_err(KnowledgeSourceError::Fold)?;
        }
        self.replay = next;
        Ok(())
    }

    fn validate_current(&self, engine: &MagicEngine) -> Result<(), KnowledgeSourceError> {
        if self.folds.keys().copied().collect::<BTreeSet<_>>()
            != engine.players().into_iter().collect::<BTreeSet<_>>()
        {
            return Err(KnowledgeSourceError::Scope);
        }
        for (viewer, fold) in &self.folds {
            let scope = fold.cursor().record().scope;
            if scope.session != engine.match_id().0
                || scope.content != engine.card_pack().canonical_hash()
                || scope.rules != engine.card_pack().ruleset().hash()
            {
                return Err(KnowledgeSourceError::Scope);
            }
            let current = engine
                .recipient_knowledge_export(*viewer, *fold.cursor(), Self::location)
                .map_err(KnowledgeSourceError::Stream)?;
            if !fold.covers(&current)
                || fold.hand(*viewer).map(|hand| &hand.record().minimum)
                    != current.hand(*viewer).map(|hand| &hand.record().minimum)
            {
                return Err(KnowledgeSourceError::Position);
            }
        }
        Ok(())
    }
}

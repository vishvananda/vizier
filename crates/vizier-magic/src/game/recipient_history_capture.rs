//! Trusted committed-batch capture. Replay only the supplied batch, with no
//! journal retained in the scratch engine and no presentation export per event.

use std::collections::{BTreeMap, BTreeSet};

use super::control_continuity::acquisition;
use super::recipient_committed_replay::CommittedReplay;
pub(in crate::game) use super::recipient_committed_replay::capture_engine;
use super::{HistorySourceError, MagicEngine, RecipientHistoryBindings, ViewerProjection};
use crate::recipient::history::{HistoryBatch, MAX_HISTORY_RECORDS};
use crate::state::{CommittedBatch, MagicEventKind};

impl RecipientHistoryBindings {
    /// Capture one trusted committed batch against its exact pre-batch engine.
    /// Event-time classification runs before each history marker, after its
    /// release consequences. Neither marker fact vector supplies evidence.
    ///
    /// This is a bootstrap/host-delivery adapter, not a rollout operation or an
    /// external transcript decoder. The caller retains the pre-batch state and
    /// supplies only the next batch; this method never walks the match journal.
    /// Install its result with the containing view, not as a second view.
    ///
    /// # Errors
    /// Rejects another scope, discontinuous or oversized batches, invalid native
    /// replay, unavailable disclosure, active-game changes and identity rotation.
    /// Failure changes neither the source bindings nor the recipient projection.
    pub fn capture_committed_batch(
        &mut self,
        base: &MagicEngine,
        projection: &mut ViewerProjection,
        batch: &CommittedBatch,
    ) -> Result<HistoryBatch, HistorySourceError> {
        self.capture_and_advance(base, projection, batch)
            .map(|(_, history)| history)
    }

    pub(in crate::game) fn capture_and_advance(
        &mut self,
        base: &MagicEngine,
        projection: &mut ViewerProjection,
        batch: &CommittedBatch,
    ) -> Result<(MagicEngine, HistoryBatch), HistorySourceError> {
        self.check_scope(base, projection)?;
        let mut staged = self.clone();
        let mut staged_projection = projection.clone();
        let mut replay = CommittedReplay::new(base, batch)?;
        check_epoch(&staged, replay.engine(), &mut staged_projection)?;
        let mut captured = BTreeSet::new();
        // The excess of each damage event, read before that event.
        let mut excess = BTreeMap::new();
        let mut output = Capture {
            batch: HistoryBatch {
                projection_epoch: projection.epoch(),
                records: Vec::new(),
            },
            units: 0,
            awaiting_turn: None,
        };
        let mut acquisition_cursor = None;
        for (index, event) in batch.events.iter().enumerate() {
            if acquisition::is_marker(event) {
                let Some(expected) = acquisition_cursor.take() else {
                    return Err(HistorySourceError::UnavailableEvidence);
                };
                if expected != event.kind {
                    return Err(HistorySourceError::UnavailableEvidence);
                }
            } else if acquisition_cursor.is_some() {
                return Err(HistorySourceError::UnavailableEvidence);
            } else if matches!(
                event.kind,
                MagicEventKind::RulesHistoryChanged { .. }
                    | MagicEventKind::RulesHistoryAppended { .. }
            ) {
                let engine = replay.engine();
                let source = super::rules_history_source_event::source_for_marker(
                    (
                        &engine.state,
                        engine.card_pack(),
                        &engine.characteristic_rules,
                    ),
                    &batch.events,
                    index,
                )
                .ok_or(HistorySourceError::UnavailableEvidence)?;
                // A single-active-flow primitive must have only one marker.
                // Never apply its draw occurrences twice from duplicate markers.
                if !captured.insert(source.sequence) {
                    return Err(HistorySourceError::UnavailableEvidence);
                }
                let none = super::turn_history::Excess::new();
                let facts = staged.capture_with_excess(
                    replay.engine(),
                    &mut staged_projection,
                    (&source.kind, excess.get(&source.sequence).unwrap_or(&none)),
                )?;
                if output.awaiting_turn.is_some() && begins_turn(&source.kind) {
                    output.begin_turn(facts)?;
                } else {
                    output.append(facts)?;
                }
            }
            let next_acquisition = batch
                .events
                .get(index + 1)
                .is_some_and(|marker| acquisition::follows(event, marker));
            let engine = replay.engine();
            let before = acquisition::scope::before(
                &engine.state,
                engine.card_pack(),
                &engine.characteristic_rules,
                event,
            )
            .map_err(|_| HistorySourceError::Engine)?;
            if engine.card_pack().tracks_control_acquisition() && begins_turn(&event.kind) {
                if output.awaiting_turn.is_some() {
                    return Err(HistorySourceError::UnavailableEvidence);
                }
                output.awaiting_turn = Some(Vec::new());
            }
            if let MagicEventKind::DamageDealt(damage) = &event.kind
                && engine.card_pack().watches_excess_damage()
            {
                let dealt = super::damage_triggers::excess_before(engine.rules_query(), damage)
                    .map_err(|_| HistorySourceError::Engine)?;
                excess.insert(event.sequence, dealt);
            }
            replay.advance(event)?;
            output.append(staged.capture_departures(
                replay.engine(),
                &staged_projection,
                &event.kind,
            )?)?;
            if let Some(before) = before {
                let engine = replay.engine();
                let observed = acquisition::scope::after(
                    &engine.state,
                    engine.card_pack(),
                    &engine.characteristic_rules,
                    &before,
                )
                .map_err(|_| HistorySourceError::Engine)?;
                // Enclosing flows have no observations in this recipient stream.
                if observed
                    .keys()
                    .any(|game| *game != engine.state.active_game_id())
                {
                    return Err(HistorySourceError::UnsupportedFlow);
                }
                let mut changes = acquisition::changes(&engine.state, observed.clone())
                    .map_err(|_| HistorySourceError::Engine)?;
                if changes.len() != usize::from(next_acquisition) {
                    return Err(HistorySourceError::UnavailableEvidence);
                }
                acquisition_cursor = changes.pop();
                if next_acquisition {
                    output.append(staged.bind_observations(
                        engine,
                        &mut staged_projection,
                        observed,
                    )?)?;
                }
            } else if next_acquisition {
                return Err(HistorySourceError::UnavailableEvidence);
            }
        }
        if output.awaiting_turn.is_some() || acquisition_cursor.is_some() {
            return Err(HistorySourceError::UnavailableEvidence);
        }
        let scratch = replay.finish()?;
        check_epoch(&staged, &scratch, &mut staged_projection)?;
        *self = staged;
        *projection = staged_projection;
        Ok((scratch, output.batch))
    }
}

struct Capture {
    batch: HistoryBatch,
    units: usize,
    // The controller can change when a duration expires at turn transition.
    // Admit the ordinary turn boundary before observations of that new turn.
    awaiting_turn: Option<Vec<crate::recipient::history::HistoryRecord>>,
}

impl Capture {
    fn append(&mut self, next: HistoryBatch) -> Result<(), HistorySourceError> {
        let units = next
            .evidence_units()
            .map_err(|_| HistorySourceError::Bound)?;
        if units > MAX_HISTORY_RECORDS - self.units {
            return Err(HistorySourceError::Bound);
        }
        self.units += units;
        self.awaiting_turn
            .as_mut()
            .unwrap_or(&mut self.batch.records)
            .extend(next.records);
        Ok(())
    }

    fn begin_turn(&mut self, facts: HistoryBatch) -> Result<(), HistorySourceError> {
        let pending = self
            .awaiting_turn
            .take()
            .ok_or(HistorySourceError::UnavailableEvidence)?;
        self.append(facts)?;
        self.batch.records.extend(pending);
        Ok(())
    }
}

fn begins_turn(kind: &MagicEventKind) -> bool {
    matches!(kind, MagicEventKind::TurnChanged { before, after, .. } if before.turn != after.turn)
}

fn check_epoch(
    bindings: &RecipientHistoryBindings,
    engine: &MagicEngine,
    projection: &mut ViewerProjection,
) -> Result<(), HistorySourceError> {
    // Use the existing rotation policy without constructing another MagicView.
    // The containing export will rebuild `seen` before ordinary pruning.
    projection.begin_projection(engine.hidden_identity_epochs());
    bindings.check_scope(engine, projection)
}

#[cfg(test)]
#[path = "recipient_history_capture_tests.rs"]
mod tests;

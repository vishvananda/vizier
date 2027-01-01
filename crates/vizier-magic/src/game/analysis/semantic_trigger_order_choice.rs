//! Recipient-visible queued triggers at a production ordering decision.
#![forbid(clippy::wildcard_enum_match_arm)]

use super::{Closure, SemanticPendingTriggerOrder, SemanticQueuedTrigger, SimulationError};
use crate::game::in_flight::InFlightStage;
use crate::state::{PendingTrigger, TriggerPlacement};
use std::collections::VecDeque;
use vizier_core::PlayerId;

#[cfg(test)]
#[path = "semantic_trigger_order_choice_tests.rs"]
mod tests;

pub(super) fn export(
    closure: &mut Closure<'_>,
    history: &mut super::super::semantic_history::History,
) -> Result<Option<SemanticPendingTriggerOrder>, SimulationError> {
    let engine = closure.engine;
    let viewer = closure.context.view.viewer;
    let Some(cursor) = engine.in_flight.as_ref() else {
        return Ok(None);
    };
    let InFlightStage::TriggerOrder { candidates } = &cursor.stage else {
        return Ok(None);
    };
    let queue = &engine.active_flow().pending_triggers;
    // A queue consisting solely of competing, already public loss rules
    // carries no private event values. The normal visibility check below
    // still has to admit every source and capture for this viewer.
    let public_loss = || {
        queue.len() > 1
            && queue.iter().all(|trigger| match &trigger.origin {
                crate::state::PendingTriggerOrigin::Card { ability, .. } => {
                    trigger.controller == cursor.decision_player
                        && trigger.captured.as_slice()
                            == [crate::state::TypedValue::Player(cursor.decision_player)]
                        && engine
                            .pack
                            .catalog()
                            .ability(*ability)
                            .is_some_and(|definition| {
                                crate::game::loss_replacement::creates(
                                    engine.pack.catalog(),
                                    definition,
                                )
                            })
                }
                crate::state::PendingTriggerOrigin::Inherent(_) => false,
            })
    };
    if engine
        .decision_authority(cursor.decision_player)
        .is_none_or(|authority| authority != viewer && !public_loss())
        || engine.boundary_work.is_some()
        || cursor.evaluation.is_some()
        || cursor.boundary_damage.is_some()
        || !cursor.activated_mana_abilities.is_empty()
        || !cursor.activated_special_mana.is_empty()
        || !cursor.object_group_selections.is_empty()
        || !cursor.discard_placement_selections.is_empty()
        || !cursor.rule_replacement_selections.is_empty()
        || queue.len() > crate::MAX_ENUMERATED_OBJECT_CANDIDATES
        || queue
            .iter()
            .any(|trigger| trigger.placement != TriggerPlacement::Ready)
        || crate::game::trigger_placement::order_candidates(&engine.state).as_ref()
            != Some(&(cursor.decision_player, candidates.clone()))
        || engine.validate_in_flight().is_err()
    {
        crate::fault_capture::note_subject(|| {
            "recipient trigger order: unsupported cursor or queue".to_owned()
        });
        return Ok(None);
    }
    let command_player = cursor.meta.player;
    let decision_player = cursor.decision_player;
    let rows = engine
        .active_flow()
        .pending_triggers
        .iter()
        .collect::<Vec<_>>();
    Ok(
        export_queue(closure, history, &rows)?.map(|queued| SemanticPendingTriggerOrder {
            command_player,
            decision_player,
            queued,
        }),
    )
}

/// The triggers that this player has ordered and that wait behind the one
/// that chooses. Triggers that still wait for an order are not part of it.
fn ordered_rows(queue: &VecDeque<PendingTrigger>, player: PlayerId) -> Vec<&PendingTrigger> {
    queue
        .iter()
        .filter(|trigger| {
            trigger.placement == TriggerPlacement::Ordered && trigger.controller == player
        })
        .collect()
}

/// A recipient choosing targets for one trigger must also retain the
/// remaining ordered occurrences. Never silently drop a hidden row of them.
pub(super) fn ordered(
    closure: &mut Closure<'_>,
    history: &mut super::super::semantic_history::History,
    player: PlayerId,
) -> Result<Vec<SemanticQueuedTrigger>, SimulationError> {
    let rows = ordered_rows(&closure.engine.active_flow().pending_triggers, player);
    if rows.len() > crate::MAX_ENUMERATED_OBJECT_CANDIDATES {
        return Err(SimulationError::IncompleteKnowledge);
    }
    export_queue(closure, history, &rows)?.ok_or(SimulationError::IncompleteKnowledge)
}

fn export_queue(
    closure: &mut Closure<'_>,
    history: &mut super::super::semantic_history::History,
    queue: &[&PendingTrigger],
) -> Result<Option<Vec<SemanticQueuedTrigger>>, SimulationError> {
    let engine = closure.engine;
    let viewer = closure.context.view.viewer;
    // A later hidden trigger must not leave snapshots introduced by an
    // earlier candidate in an otherwise opaque recipient graph.
    let retained = closure.pending.len();
    let queued = queue
        .iter()
        .map(|trigger| match &trigger.origin {
            crate::state::PendingTriggerOrigin::Card { source, .. } => {
                Ok(SemanticQueuedTrigger::Card {
                    source: closure.reference(source)?,
                    announcement: super::super::semantic_trigger_payload::export_pending(
                        engine,
                        viewer,
                        trigger,
                        |reference| closure.reference(reference),
                    )?,
                })
            }
            crate::state::PendingTriggerOrigin::Inherent(kind) => {
                let subject = match trigger.captured.as_slice() {
                    [] => None,
                    [crate::state::TypedValue::Object(subject)] => Some(subject),
                    _ => return Err(SimulationError::InvalidObservation),
                };
                Ok(SemanticQueuedTrigger::Inherent(closure.inherent(
                    trigger.controller,
                    *kind,
                    subject,
                )?))
            }
        })
        .collect::<Result<Vec<_>, SimulationError>>();
    let mut queued = match queued {
        Ok(queued) => queued,
        Err(error) => {
            crate::fault_capture::note_subject(|| {
                format!("recipient trigger order payload: {error:?}")
            });
            for id in closure.pending.drain(retained..) {
                closure.past.remove(&id);
            }
            return if error == SimulationError::IncompleteKnowledge {
                Ok(None)
            } else {
                Err(error)
            };
        }
    };
    for row in &mut queued {
        if let SemanticQueuedTrigger::Card { announcement, .. } = row {
            announcement.export_registered_timestamp(engine, history)?;
        }
    }
    Ok(Some(queued))
}

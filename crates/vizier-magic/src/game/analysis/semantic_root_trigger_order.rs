//! Install a recipient-permitted queued trigger batch using local identities.

#![forbid(clippy::wildcard_enum_match_arm)]
use super::{RootBinder, setup_error};
use crate::game::semantic_setup::SemanticSetup;
use crate::state::MagicEventKind;
use crate::{SemanticEffectBinder, SemanticReferenceGraph, SimulationError};

/// Install only a complete, recipient-visible queue. A later hidden
/// trigger cannot be silently dropped: production ordering depends on queue
/// order and on every trigger that follows the current controller group.
pub(super) fn install(
    setup: &mut SemanticSetup,
    graph: &SemanticReferenceGraph,
    binder: &mut RootBinder<'_>,
) -> Result<(), SimulationError> {
    use crate::state::TriggerPlacement;
    let (rows, placement) = if let Some(order) = &graph.pending_trigger_order {
        (&order.queued, TriggerPlacement::Ready)
    } else if let Some(targets) = &graph.pending_targets
        && !targets.ordered_triggers.is_empty()
    {
        (&targets.ordered_triggers, TriggerPlacement::Ordered)
    } else {
        return Ok(());
    };
    if rows.len() > crate::MAX_ENUMERATED_OBJECT_CANDIDATES {
        return Err(SimulationError::WorkBudget);
    }
    let engine = setup.engine();
    let (game, flow) = (engine.state.active_game_id(), engine.active_flow_id());
    let caused_by = engine.state.next_event;
    let next = engine.state.next_trigger.0;
    let mut queued = std::collections::VecDeque::with_capacity(rows.len());
    for (index, row) in rows.iter().enumerate() {
        let index = u64::try_from(index).map_err(|_| SimulationError::WorkBudget)?;
        let trigger =
            crate::state::TriggerId(next.checked_add(index).ok_or(SimulationError::WorkBudget)?);
        queued.push_back(match row {
            crate::SemanticQueuedTrigger::Card {
                source,
                announcement,
            } => {
                let source = SemanticEffectBinder::object(binder, source)?;
                announcement
                    .rebind_registered_timestamp(engine, binder)?
                    .reconstruct_pending(
                        engine,
                        crate::LocalPendingTrigger {
                            source,
                            trigger,
                            caused_by,
                            placement,
                        },
                        |reference| SemanticEffectBinder::object(binder, reference),
                    )?
            }
            crate::SemanticQueuedTrigger::Inherent(announcement) => super::inherent::pending(
                engine,
                announcement,
                binder,
                trigger,
                placement,
            )?,
        });
    }
    setup
        .stage(vec![MagicEventKind::PendingTriggersChanged {
            game,
            flow,
            before: engine.active_flow().pending_triggers.clone(),
            after: queued,
        }])
        .map_err(setup_error)
}

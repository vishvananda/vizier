//! Install a recipient-permitted queued trigger batch using local identities.

use super::{RootBinder, setup_error};
use crate::game::semantic_setup::SemanticSetup;
use crate::state::MagicEventKind;
use crate::{SemanticEffectBinder, SemanticReferenceGraph, SimulationError};

/// Install only a complete, recipient-visible ready queue. A later hidden
/// trigger cannot be silently dropped: production ordering depends on queue
/// order and on every trigger that follows the current controller group.
pub(super) fn install(
    setup: &mut SemanticSetup,
    graph: &SemanticReferenceGraph,
    binder: &mut RootBinder<'_>,
) -> Result<(), SimulationError> {
    let Some(order) = &graph.pending_trigger_order else {
        return Ok(());
    };
    if order.queued.len() > crate::MAX_ENUMERATED_OBJECT_CANDIDATES {
        return Err(SimulationError::WorkBudget);
    }
    let engine = setup.engine();
    let (game, flow) = (engine.state.active_game_id(), engine.active_flow_id());
    let caused_by = engine.state.next_event;
    let next = engine.state.next_trigger.0;
    let mut queued = std::collections::VecDeque::with_capacity(order.queued.len());
    for (index, row) in order.queued.iter().enumerate() {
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
                            placement: crate::state::TriggerPlacement::Ready,
                        },
                        |reference| SemanticEffectBinder::object(binder, reference),
                    )?
            }
            crate::SemanticQueuedTrigger::Inherent(announcement) => super::inherent::pending(
                engine,
                announcement,
                binder,
                trigger,
                crate::state::TriggerPlacement::Ready,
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

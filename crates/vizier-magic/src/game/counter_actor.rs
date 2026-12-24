//! The player who puts or removes counters on a permanent (rule 122.6). The
//! event records them once, as it is staged, and every observer reads them
//! there.
#![forbid(clippy::wildcard_enum_match_arm)]

use vizier_content_magic::TriggerControllerScope;
use vizier_core::PlayerId;

use super::EngineFault;
use super::command::BoundaryContext;
use super::query::RulesQuery;
use crate::state::{MagicEventKind, MagicState, ObjectRole, RulesSource};

/// The controller of the spell or ability that resolves now.
pub(super) fn resolving_controller(query: RulesQuery<'_>) -> Option<PlayerId> {
    let resolving = query.active_flow().stack.resolving.as_ref()?;
    super::trigger_reference::reference_controller(query, resolving)
}

/// Whether the player of a counter change stands in this relation to the
/// controller of a watching ability.
pub(super) fn stands(
    query: RulesQuery<'_>,
    scope: TriggerControllerScope,
    controller: PlayerId,
    by: PlayerId,
) -> bool {
    if scope == TriggerControllerScope::SourceController {
        by == controller
    } else {
        scope == TriggerControllerScope::OpponentOfSourceController
            && query.players_are_opponents(controller, by)
    }
}

/// Names the player of one counter change.
///
/// While a spell or ability resolves, its controller puts or removes the
/// counters. Otherwise the controller of the object does: they pay its costs
/// (rule 118), and a turn-based action puts counters for them (rules 714.3a
/// and 714.3b). A state-based action has no player (rule 704.1).
pub(super) fn record(
    state: &MagicState,
    context: &BoundaryContext<'_>,
    kind: &mut MagicEventKind,
) -> Result<(), EngineFault> {
    let MagicEventKind::ObjectCounterChanged { object, by, .. } = kind else {
        return Ok(());
    };
    if by.is_some() || context.source == RulesSource::Rule(super::state_based::STATE_BASED_RULE) {
        return Ok(());
    }
    let query = context
        .queries
        .for_flow(state, state.active_flow_address())
        .map_err(|_| EngineFault::ZoneTriggerRegion)?;
    *by = if query.active_flow().stack.resolving.is_some() {
        resolving_controller(query)
    } else {
        match query
            .object(*object)
            .map(|object| (&object.role, object.id))
        {
            Some((ObjectRole::Permanent(_), id)) => {
                query
                    .current_characteristics_shared(id)
                    .map_err(|_| EngineFault::Characteristics)?
                    .controller
            }
            _ => query.owner(*object),
        }
    };
    Ok(())
}

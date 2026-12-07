//! Observe zone changes and creations at the command event boundary.
use super::super::counter_removal_trigger::LastRemoval;
use super::super::triggers::DepartureLimits;
use super::{
    BoundaryContext, CommittedEvent, EngineFault, EventTransaction, MagicEventKind, PlayerId,
};

pub(super) fn collect_boundary_zone_triggers(
    transaction: &EventTransaction<'_>,
    context: &mut BoundaryContext<'_>,
    event: &CommittedEvent,
    state_based_removals: &mut Vec<LastRemoval>,
    departure_limits: &mut DepartureLimits,
) -> Result<Vec<MagicEventKind>, EngineFault> {
    super::super::day_night_abilities::collect(
        transaction.state(),
        context.pack,
        context.rules,
        event,
        context.observed_triggers,
    )?;
    super::super::room::collect(
        transaction.state(),
        context.pack,
        context.rules,
        event,
        context.observed_triggers,
    )?;
    super::super::collect_evidence_triggers::collect(
        transaction.state(),
        context.pack,
        context.rules,
        event,
        context.observed_triggers,
    )?;
    if let MagicEventKind::FaceStateChanged {
        object,
        before,
        after,
    } = &event.kind
        && before.face_down.is_some()
        && after.face_down.is_none()
    {
        crate::game::triggers::collect_face_up_triggers(
            transaction.state(),
            context.queries,
            *object,
            event.sequence,
            context.observed_triggers,
        )?;
    }
    if let Some(removal) = LastRemoval::from_event(event) {
        if removal.is_state_based_cancellation(&event.provenance.source) {
            state_based_removals.push(removal);
        } else if let Ok(query) = context.queries.for_flow(
            transaction.state(),
            transaction.state().active_flow_address(),
        ) {
            removal.collect(query, context.observed_triggers)?;
        }
    }
    super::super::saga::collect_triggers(
        transaction.state(),
        context.queries,
        event,
        context.observed_triggers,
    )?;
    if matches!(event.kind, MagicEventKind::DungeonProgressChanged { .. }) {
        return super::super::dungeon::room_trigger_events(
            transaction.state(),
            context.queries,
            event,
        );
    }
    if super::super::class_level::observes_event(&event.kind) {
        super::super::class_level::collect_triggers(
            super::super::query::RulesQuery::new(transaction.state(), context.pack, context.rules),
            std::slice::from_ref(event),
            context.observed_triggers,
        )?;
    }
    if let Some((batch, drawing_player)) = zone_trigger_input(&event.kind) {
        let mut events = Vec::new();
        events.extend(crate::game::triggers::collect_zone_triggers(
            transaction.state(),
            context.queries,
            batch,
            event.sequence,
            drawing_player,
            context.observed_triggers,
            departure_limits,
        )?);
        Ok(events)
    } else if let MagicEventKind::ObjectCreated { object, .. } = &event.kind {
        crate::game::triggers::collect_created_triggers(
            transaction.state(),
            context.pack,
            context.rules,
            object.id,
            event.sequence,
            context.observed_triggers,
        )
    } else {
        Ok(Vec::new())
    }
}

/// CR 603.10 checks these abilities after the entire state-based batch. Both
/// counter deductions are visible, and departed permanents cannot observe it.
pub(super) fn collect_state_based_counter_removals(
    transaction: &EventTransaction<'_>,
    context: &mut BoundaryContext<'_>,
    removals: Vec<LastRemoval>,
) -> Result<(), EngineFault> {
    if !removals.is_empty()
        && let Ok(query) = context.queries.for_flow(
            transaction.state(),
            transaction.state().active_flow_address(),
        )
    {
        for removal in removals {
            removal.collect(query, context.observed_triggers)?;
        }
    }
    Ok(())
}

pub(super) fn snapshot_departure_limits(
    transaction: &EventTransaction<'_>,
    context: &BoundaryContext<'_>,
    event: &CommittedEvent,
) -> Result<DepartureLimits, EngineFault> {
    match zone_trigger_input(&event.kind) {
        Some((batch, _)) => DepartureLimits::snapshot(transaction.state(), context.queries, batch),
        None => Ok(DepartureLimits::default()),
    }
}

fn zone_trigger_input(
    kind: &MagicEventKind,
) -> Option<(&crate::state::ZoneChangeBatch, Option<PlayerId>)> {
    match kind {
        MagicEventKind::ZoneChanged(batch) => Some((batch, None)),
        MagicEventKind::CardsDrawn { cards, player, .. } => Some((cards, Some(*player))),
        _ => None,
    }
}

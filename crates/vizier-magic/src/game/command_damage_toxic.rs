//! Damage consequences commit before damage-trigger conditions are observed.
use super::{
    BoundaryContext, CauseRef, CommittedEvent, EngineFault, EventTransaction, MagicEventKind,
    stage_boundary_events,
};

pub(super) fn stage(
    transaction: &mut EventTransaction<'_>,
    context: &mut BoundaryContext<'_>,
    event: &CommittedEvent,
    parent: vizier_core::EventSeq,
) -> Result<Vec<CommittedEvent>, EngineFault> {
    let MagicEventKind::DamageDealt(damage) = &event.kind else {
        return Ok(Vec::new());
    };
    let counters = crate::game::damage_toxic::counter_events(
        transaction.state(),
        context.pack,
        context.rules,
        damage,
    )?;
    if counters.is_empty() {
        return Ok(Vec::new());
    }
    stage_boundary_events(
        transaction,
        context,
        CauseRef::Event(parent),
        Some(parent),
        counters,
    )
}

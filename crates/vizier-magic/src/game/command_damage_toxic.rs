//! Damage consequences commit before damage-trigger conditions are observed.
use super::{
    BoundaryContext, CauseRef, CommittedEvent, EngineFault, EventTransaction, stage_boundary_events,
};

pub(super) fn stage(
    transaction: &mut EventTransaction<'_>,
    context: &mut BoundaryContext<'_>,
    damage: &crate::state::DamageEvent,
    parent: vizier_core::EventSeq,
) -> Result<Vec<CommittedEvent>, EngineFault> {
    let counters = crate::game::damage_toxic::counter_events(
        transaction.state(),
        context.pack,
        context.rules,
        damage,
    )?;
    let mut committed = Vec::new();
    let mut parent = parent;
    // The count rules take the counters of damage by their source, so these
    // events do not ask them.
    let queries = context.queries;
    context.queries = queries.without_counts();
    let staged = stage_toxic_and_counted(
        transaction,
        context,
        damage,
        queries,
        counters,
        &mut parent,
        &mut committed,
    );
    context.queries = queries;
    staged?;
    Ok(committed)
}

fn stage_toxic_and_counted(
    transaction: &mut EventTransaction<'_>,
    context: &mut BoundaryContext<'_>,
    damage: &crate::state::DamageEvent,
    queries: crate::game::query_environment::RulesEnvironment<'_>,
    toxic: Vec<crate::state::MagicEventKind>,
    parent: &mut vizier_core::EventSeq,
    committed: &mut Vec<CommittedEvent>,
) -> Result<(), EngineFault> {
    let original = toxic.clone();
    if !toxic.is_empty() {
        committed.extend(stage_boundary_events(
            transaction,
            context,
            CauseRef::Event(*parent),
            Some(*parent),
            toxic,
        )?);
        *parent = committed.last().map_or(*parent, |last| last.sequence);
    }
    let counted = crate::game::counted_replacement::after_damage(
        transaction.state(),
        queries,
        damage,
        &original,
    )?;
    if !counted.is_empty() {
        committed.extend(stage_boundary_events(
            transaction,
            context,
            CauseRef::Event(*parent),
            Some(*parent),
            counted,
        )?);
    }
    Ok(())
}

//! Exile replacement outcomes are known before the physical meld admission.
use super::{
    BoundaryContext, CauseRef, CommittedEvent, EngineFault, EventTransaction,
    stage_boundary_events, stage_zone_changes,
};
use crate::state::{MagicEventKind, ZoneChangeContext};
use vizier_core::EventSeq;

pub(super) fn stage(
    transaction: &mut EventTransaction<'_>,
    context: &mut BoundaryContext<'_>,
    cause: CauseRef,
    parent: Option<EventSeq>,
    plan: &crate::state::ConditionalZoneMovePlan,
) -> Result<Vec<CommittedEvent>, EngineFault> {
    let crate::state::ConditionalZoneMovePlan::Meld {
        requests,
        result,
        controller,
        attacking,
        entry_designations,
    } = plan
    else {
        return Err(EngineFault::InvalidResolutionEffect);
    };
    let (result, controller) = (*result, *controller);
    let attacking = attacking.as_ref();
    if requests.len() != 2 {
        return Err(EngineFault::InvalidResolutionEffect);
    }
    let mut staged = stage_zone_changes(transaction, context, cause, parent, requests)?;
    let successors = requests
        .iter()
        .map(|request| super::conditional_zone_move_successor(&staged, request, false))
        .collect::<Option<Vec<_>>>();
    let Some(successors) = successors else {
        return Ok(staged);
    };
    let join = crate::state::propose_meld_join(
        transaction.state(),
        &ZoneChangeContext {
            catalog: context.pack.catalog(),
            characteristic_rules: context.rules,
        },
        [successors[0], successors[1]],
        result,
        controller,
        attacking.is_some(),
    )
    .map_err(|_| EngineFault::InvalidResolutionEffect)?;
    let Some(mut join) = join else {
        return Ok(staged);
    };
    let query =
        crate::game::query::RulesQuery::new(transaction.state(), context.pack, context.rules);
    let entering =
        query.entering_abilities_of_meld(&join, crate::game::meld_entry::own(query, &join)?)?;
    let MagicEventKind::ObjectCreated { object, .. } = &mut join.creation else {
        return Err(EngineFault::InvalidResolutionEffect);
    };
    object.designations =
        crate::state::perpetual::carried(&object.designations, entry_designations.clone()).into();
    crate::game::meld_entry::prepare(
        crate::game::query::RulesQuery::new(transaction.state(), context.pack, context.rules),
        object,
        &join.retirement,
        successors[0],
        &entering,
    )?;
    let joined = object.id;
    let (join_cause, join_parent) = staged.last().map_or((cause, parent), |event| {
        (CauseRef::Event(event.sequence), Some(event.sequence))
    });
    staged.extend(stage_boundary_events(
        transaction,
        context,
        join_cause,
        join_parent,
        vec![MagicEventKind::ZoneChanged(join.retirement), join.creation],
    )?);
    if let Some(entry) = attacking {
        let events = crate::game::ninjutsu::enter_attacking(
            transaction.state(),
            context.pack,
            context.rules,
            joined,
            entry,
        )?;
        let (entry_cause, entry_parent) = staged.last().map_or((cause, parent), |event| {
            (CauseRef::Event(event.sequence), Some(event.sequence))
        });
        staged.extend(stage_boundary_events(
            transaction,
            context,
            entry_cause,
            entry_parent,
            events,
        )?);
    }
    Ok(staged)
}

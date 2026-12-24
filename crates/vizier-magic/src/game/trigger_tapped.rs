use super::{EngineFault, query::RulesQuery};
use crate::state::{MagicEventKind, ObjectRole, TargetRef};

pub(super) fn push_mutation<'a>(
    query: impl Into<RulesQuery<'a>>,
    source_plan: Option<&super::payment::ManaSourcePaymentPlan>,
    target: &TargetRef,
    tapped: bool,
    actor: Option<vizier_core::PlayerId>,
    mutations: &mut Vec<MagicEventKind>,
) -> Result<(), EngineFault> {
    if let Some(mut mutation) = mutation(query.into(), source_plan, target, tapped)? {
        if tapped && let MagicEventKind::PermanentChanged { tapped_by, .. } = &mut mutation {
            *tapped_by = actor;
        }
        mutations.push(mutation);
    }
    Ok(())
}

pub(super) fn mutation(
    query: RulesQuery<'_>,
    source_plan: Option<&super::payment::ManaSourcePaymentPlan>,
    target: &TargetRef,
    tapped: bool,
) -> Result<Option<MagicEventKind>, EngineFault> {
    let object = &crate::game::object_target(target)?;
    if source_plan.is_some_and(|source_plan| {
        source_plan
            .zone_change_batches
            .iter()
            .flatten()
            .any(|request| request.object == *object)
    }) {
        return Ok(None);
    }
    Ok(state_mutation(
        query,
        *object,
        tapped,
        source_plan.map_or(&[], |plan| plan.mutations.as_slice()),
    ))
}

pub(super) fn state_mutation(
    query: RulesQuery<'_>,
    object: vizier_core::ObjectId,
    tapped: bool,
    pending: &[MagicEventKind],
) -> Option<MagicEventKind> {
    let Some(ObjectRole::Permanent(current)) = query.object(object).map(|object| &object.role)
    else {
        return None;
    };
    if current.phased_out {
        return None;
    }
    let before = pending
        .iter()
        .rev()
        .find_map(|mutation| match mutation {
            MagicEventKind::PermanentChanged {
                object: changed,
                after,
                ..
            } if *changed == object => Some(after),
            _ => None,
        })
        .unwrap_or(current);
    if before.phased_out || before.tapped == tapped {
        return None;
    }
    // A permanent that can't become untapped pays no cost by untapping and
    // loses no stun counter for it.
    if !tapped && !super::forbidden_change::can_untap(query, object) {
        return None;
    }
    if !tapped
        && let Some(event) = super::counter_replacement::untap_replacement(
            query,
            object,
            before.tapped,
            tapped,
            pending,
        )
    {
        return Some(event);
    }
    let mut after = before.clone();
    after.set_tapped(tapped, query.next_timestamp());
    Some(MagicEventKind::PermanentChanged {
        object,
        before: before.clone(),
        after,
        tapped_by: None,
    })
}

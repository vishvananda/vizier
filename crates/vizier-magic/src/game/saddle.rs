//! CR 702.171: saddled is an incarnation-local designation, not a characteristic.
use super::{EngineFault, query::RulesQuery};
use crate::state::{
    DesignationOccurrenceId, DesignationState, Duration, MagicEventKind, ObjectRole, RuleTag,
    RulesSource, SADDLED_DESIGNATION, TargetRef, TurnIdRef, TypedValue, ZoneKind,
};
use vizier_core::ObjectId;

pub(super) const SADDLE_RULE: RuleTag = RuleTag(702_171);

pub(super) fn is_saddled(query: RulesQuery<'_>, object: ObjectId) -> bool {
    query.object(object).is_some_and(|state| {
        state.location == query.location(ZoneKind::Battlefield, None)
            && state.designations.iter().any(|d| {
                d.kind == SADDLED_DESIGNATION
                    && d.value == TypedValue::Bool(true)
                    && query.duration_active(&d.duration)
            })
    })
}

pub(super) fn plan(
    query: RulesQuery<'_>,
    target: &TargetRef,
    mutations: &mut Vec<MagicEventKind>,
) -> Result<(), EngineFault> {
    let object = super::object_target(target)?;
    let Some(state) = query.object(object) else {
        return Ok(());
    };
    if state.location != query.location(ZoneKind::Battlefield, None)
        || !matches!(&state.role, ObjectRole::Permanent(status) if !status.phased_out)
    {
        return Ok(());
    }
    let before = mutations
        .iter()
        .rev()
        .find_map(|change| match change {
            MagicEventKind::ObjectDesignationsChanged {
                object: changed,
                after,
                ..
            } if *changed == object => Some(after.clone()),
            _ => None,
        })
        .unwrap_or_else(|| state.designations.clone());
    if before.iter().any(|d| d.kind == SADDLED_DESIGNATION) {
        return Ok(());
    }
    let mut id = DesignationOccurrenceId(query.next_transaction().0);
    while before.iter().any(|d| d.id == id) {
        id.0 = id.0.wrapping_add(1);
    }
    let mut after = before.clone();
    after.push(DesignationState {
        id,
        kind: SADDLED_DESIGNATION,
        slot: 0,
        value: TypedValue::Bool(true),
        source: RulesSource::Rule(SADDLE_RULE),
        created_at: query.next_timestamp(),
        duration: Duration::UntilEndOfTurn(TurnIdRef {
            game: query.address().game,
            flow: query.active_flow_id(),
            turn: query.active_flow().turn.turn,
        }),
    });
    mutations.push(MagicEventKind::ObjectDesignationsChanged {
        object,
        before,
        after,
    });
    Ok(())
}

#[cfg(test)]
#[path = "saddle_tests.rs"]
pub(in crate::game) mod tests;

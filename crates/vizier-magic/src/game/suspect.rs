//! CR 701.60: suspected belongs to a permanent's exact incarnation.
use super::{EngineFault, query::RulesQuery};
use crate::state::{
    DesignationOccurrenceId, DesignationState, Duration, MagicEventKind, ObjectReference,
    ObjectRole, RuleTag, RulesSource, SUSPECTED_DESIGNATION, TargetRef, TypedValue, ZoneKind,
};
use vizier_engine::designation_unique::{DesignationAccess, plan_remove, plan_unique};
pub(super) const RULE: RuleTag = RuleTag(70160);
struct Access<'a> {
    query: RulesQuery<'a>,
    object: vizier_core::ObjectId,
    before: Vec<DesignationState>,
}
impl DesignationAccess for Access<'_> {
    type Record = DesignationState;
    fn eligible(&self) -> bool {
        true
    }
    fn records(&self) -> &[Self::Record] {
        &self.before
    }
    fn kind(record: &Self::Record) -> crate::state::DesignationKindId {
        record.kind
    }
    fn create(&self, kind: crate::state::DesignationKindId) -> Self::Record {
        let mut id = DesignationOccurrenceId(self.query.next_transaction().0);
        while self.before.iter().any(|record| record.id == id) {
            id.0 = id.0.wrapping_add(1);
        }
        DesignationState {
            id,
            kind,
            slot: 0,
            value: TypedValue::Bool(true),
            source: RulesSource::Rule(RULE),
            created_at: self.query.next_timestamp(),
            duration: Duration::WhileSource(ObjectReference::Live(self.object)),
        }
    }
}
fn access<'a>(
    query: RulesQuery<'a>,
    target: &TargetRef,
    mutations: &[MagicEventKind],
) -> Result<Option<Access<'a>>, EngineFault> {
    let object = super::object_target(target)?;
    let Some(permanent) = query.object(object) else {
        return Ok(None);
    };
    if !matches!(&permanent.role, ObjectRole::Permanent(status) if !status.phased_out)
        || permanent.location != query.location(ZoneKind::Battlefield, None)
    {
        return Ok(None);
    }
    let before = mutations
        .iter()
        .rev()
        .find_map(|event| match event {
            MagicEventKind::ObjectDesignationsChanged {
                object: changed,
                after,
                ..
            } if *changed == object => Some(after.clone()),
            _ => None,
        })
        .unwrap_or_else(|| permanent.designations.clone());
    Ok(Some(Access {
        query,
        object,
        before: before.to_vec(),
    }))
}
pub(super) fn plan(
    query: RulesQuery<'_>,
    target: &TargetRef,
    mutations: &mut Vec<MagicEventKind>,
) -> Result<(), EngineFault> {
    let Some(access) = access(query, target, mutations)? else {
        return Ok(());
    };
    if super::object_change::prohibited(
        query,
        access.object,
        vizier_rules::ObjectChange::BecomeSuspected,
    ) {
        return Ok(());
    }
    let after = plan_unique(&access, SUSPECTED_DESIGNATION);
    push(access, after, mutations);
    Ok(())
}
pub(super) fn remove(
    query: RulesQuery<'_>,
    target: &TargetRef,
    mutations: &mut Vec<MagicEventKind>,
) -> Result<(), EngineFault> {
    let Some(access) = access(query, target, mutations)? else {
        return Ok(());
    };
    let after = plan_remove(&access, SUSPECTED_DESIGNATION);
    push(access, after, mutations);
    Ok(())
}
pub(super) fn remove_status(
    query: RulesQuery<'_>,
    target: &TargetRef,
    status: vizier_rules::ObjectStatusRemoval,
    mutations: &mut Vec<MagicEventKind>,
) -> Result<(), EngineFault> {
    let Some(access) = access(query, target, mutations)? else {
        return Ok(());
    };
    let kind = match status {
        vizier_rules::ObjectStatusRemoval::Prepared => crate::state::PREPARED_DESIGNATION,
        vizier_rules::ObjectStatusRemoval::Suspected => SUSPECTED_DESIGNATION,
    };
    let after = plan_remove(&access, kind);
    push(access, after, mutations);
    Ok(())
}
fn push(
    access: Access<'_>,
    after: Option<Vec<DesignationState>>,
    mutations: &mut Vec<MagicEventKind>,
) {
    if let Some(after) = after {
        mutations.push(MagicEventKind::ObjectDesignationsChanged {
            object: access.object,
            before: access.before.into(),
            after: after.into(),
        });
    }
}

#[cfg(test)]
#[path = "suspect_tests.rs"]
pub(crate) mod tests;

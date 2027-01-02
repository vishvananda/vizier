//! Unique boolean designations of one permanent (rule 400.7). Neither a
//! copied characteristic nor a successor of that object receives the mark.
use super::{EngineFault, query::RulesQuery};
use crate::state::{
    DesignationOccurrenceId, DesignationState, Duration, MagicEventKind, ObjectRole, RuleTag,
    RulesSource, SOLVED_DESIGNATION, TargetRef, TypedValue, ZoneKind,
};
use vizier_engine::designation_unique::{DesignationAccess, plan_unique};
pub(super) const HARNESS_RULE: RuleTag = RuleTag(70_558);

#[derive(Clone, Copy)]
pub(super) enum Mark {
    Solved,
    Harnessed,
}

struct Access<'a> {
    query: RulesQuery<'a>,
    object: vizier_core::ObjectId,
    before: Vec<DesignationState>,
    rule: RuleTag,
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
            source: RulesSource::Rule(self.rule),
            created_at: self.query.next_timestamp(),
            duration: Duration::Permanent,
        }
    }
}
fn access<'a>(
    rule: RuleTag,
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
        .find_map(|event| {
            if let MagicEventKind::ObjectDesignationsChanged {
                object: changed,
                after,
                ..
            } = event
                && *changed == object
            {
                Some(after.clone())
            } else {
                None
            }
        })
        .unwrap_or_else(|| permanent.designations.clone());
    Ok(Some(Access {
        rule,
        query,
        object,
        before: before.to_vec(),
    }))
}
pub(super) fn plan(
    mark: Mark,
    query: RulesQuery<'_>,
    target: &TargetRef,
    mutations: &mut Vec<MagicEventKind>,
) -> Result<(), EngineFault> {
    let (kind, rule) = match mark {
        Mark::Solved => (SOLVED_DESIGNATION, super::case::RULE),
        Mark::Harnessed => (crate::state::HARNESSED_DESIGNATION, HARNESS_RULE),
    };
    let Some(access) = access(rule, query, target, mutations)? else {
        return Ok(());
    };
    let after = plan_unique(&access, kind);
    if let Some(after) = after {
        mutations.push(MagicEventKind::ObjectDesignationsChanged {
            object: access.object,
            before: access.before.into(),
            after: after.into(),
        });
    }
    Ok(())
}

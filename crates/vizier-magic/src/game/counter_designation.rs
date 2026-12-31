//! Magic's counter and designation proposals for one live permanent incarnation.
use super::{EngineFault, query::RulesQuery};
use crate::state::{
    DesignationKindId, DesignationOccurrenceId, DesignationState, Duration, MagicEventKind,
    ObjectRole, RuleTag, RulesSource, TargetRef, TypedValue, ZoneKind,
};
use vizier_engine::counter_designation::{CounterDesignationHooks, counter_then_designate};

pub(super) fn plan(
    query: RulesQuery<'_>,
    target: &TargetRef,
    amount: i64,
    designation: (DesignationKindId, RuleTag, TypedValue),
    mutations: &mut Vec<MagicEventKind>,
) -> Result<(), EngineFault> {
    if amount < 0 {
        return Err(EngineFault::InvalidResolutionEffect);
    }
    let object = super::object_target(target)?;
    let Some(permanent) = query.object(object) else {
        return Ok(());
    };
    if !matches!(&permanent.role, ObjectRole::Permanent(status) if !status.phased_out)
        || permanent.location != query.location(ZoneKind::Battlefield, None)
    {
        return Ok(());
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
    counter_then_designate(&mut Hooks {
        query,
        target,
        amount,
        designation,
        before: before.to_vec(),
        mutations,
    })?;
    Ok(())
}

struct Hooks<'a, 'b> {
    query: RulesQuery<'a>,
    target: &'b TargetRef,
    amount: i64,
    designation: (DesignationKindId, RuleTag, TypedValue),
    before: Vec<DesignationState>,
    mutations: &'b mut Vec<MagicEventKind>,
}
impl CounterDesignationHooks for Hooks<'_, '_> {
    type Error = EngineFault;
    fn is_designated(&self) -> bool {
        self.before.iter().any(|d| d.kind == self.designation.0)
    }
    fn change_counters(&mut self) -> Result<(), EngineFault> {
        super::source_counter::change_target(
            self.query,
            self.target,
            vizier_content_magic::CounterKind::PlusOnePlusOne.runtime_tag(),
            self.amount,
            self.mutations,
        )
    }
    fn designate(&mut self) -> Result<(), EngineFault> {
        let mut after = self.before.clone();
        let mut id = DesignationOccurrenceId(self.query.next_transaction().0);
        while after.iter().any(|d| d.id == id) {
            id.0 = id.0.wrapping_add(1);
        }
        after.push(DesignationState {
            id,
            kind: self.designation.0,
            slot: 0,
            value: self.designation.2.clone(),
            source: RulesSource::Rule(self.designation.1),
            created_at: self.query.next_timestamp(),
            duration: Duration::Permanent,
        });
        self.mutations
            .push(MagicEventKind::ObjectDesignationsChanged {
                object: super::object_target(self.target)?,
                before: self.before.clone().into(),
                after: after.into(),
            });
        Ok(())
    }
}

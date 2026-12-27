use vizier_content_magic::TargetPredicate;
use vizier_core::PlayerId;

use crate::state::{LastKnownId, ObjectReference, StackChoices, ZoneChangeRequest, ZoneMoveReason};

use super::super::MagicEngine;

pub(super) struct PlanContext<'a> {
    pub(super) preceding_zone_changes: usize,
    pub(super) requests: &'a mut Vec<Vec<ZoneChangeRequest>>,
    pub(super) locked_choices: &'a mut StackChoices,
}

pub(super) fn plan_objects(
    engine: &MagicEngine,
    player: PlayerId,
    subject: super::super::in_flight::InFlightSubject,
    printed_objects: &[ObjectReference],
    predicate: &TargetPredicate,
    plan: &mut PlanContext<'_>,
) -> Option<()> {
    let start = plan.requests.len();
    let paid = vizier_engine::object_cost::execute(
        &mut Rules {
            engine,
            player,
            subject,
            predicate,
            preceding_zone_changes: plan.preceding_zone_changes,
            requests: plan.requests,
        },
        printed_objects,
    )
    .ok()?;
    super::lock::merge_from(plan.requests, start);
    for (index, reference) in paid.into_iter().enumerate() {
        plan.locked_choices.ordered_objects[index] = reference;
    }
    Some(())
}

struct Rules<'a, 'b> {
    engine: &'a MagicEngine,
    player: PlayerId,
    subject: super::super::in_flight::InFlightSubject,
    predicate: &'a TargetPredicate,
    preceding_zone_changes: usize,
    requests: &'b mut Vec<Vec<ZoneChangeRequest>>,
}
impl vizier_engine::object_cost::ObjectCostRules for Rules<'_, '_> {
    type Choice = ObjectReference;
    type Object = vizier_core::ObjectId;
    type Paid = ObjectReference;
    type Error = ();
    fn resolve(&self, choice: &ObjectReference) -> Result<vizier_core::ObjectId, ()> {
        match choice {
            ObjectReference::Live(object) => Ok(*object),
            ObjectReference::LastKnown(_) => Err(()),
        }
    }
    fn repeated(&self) {}
    fn eligible(&self, object: &vizier_core::ObjectId) -> Result<(), ()> {
        self.engine
            .sacrifice_cost_object_matches(self.player, self.subject, self.predicate, *object)
            .then_some(())
            .ok_or(())
    }
    fn pay(&mut self, object: &vizier_core::ObjectId) -> Result<ObjectReference, ()> {
        let owner = self.engine.owner(*object).ok_or(())?;
        let prior_moves = self.requests.iter().map(Vec::len).sum::<usize>();
        self.requests.push(vec![
            self.engine
                .additional_cost_move(*object, owner)
                .with_reason(ZoneMoveReason::Sacrifice),
        ]);
        let lki_index = self
            .engine
            .state
            .last_known
            .len()
            .checked_add(self.preceding_zone_changes)
            .ok_or(())?
            .checked_add(prior_moves)
            .ok_or(())?;
        Ok(ObjectReference::LastKnown(LastKnownId::from_index(
            u32::try_from(lki_index).map_err(|_| ())?,
        )))
    }
}

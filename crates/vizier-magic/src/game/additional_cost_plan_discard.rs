//! Typed discard eligibility and zone-move capture hook for the shared object-cost owner.
use super::{
    AdditionalCostDefinition, DiscardCause, LastKnownId, MagicEngine, ObjectReference, PlayerId,
    StackChoices, ZoneChangeRequest, ZoneMoveReason,
};
use crate::game::in_flight::InFlightSubject;
use vizier_core::ObjectId;
use vizier_engine::object_cost::{self, ObjectCostRules};

impl MagicEngine {
    pub(super) fn plan_typed_discard_cost(
        &self,
        player: PlayerId,
        subject: InFlightSubject,
        choices: &StackChoices,
        objects: &[ObjectReference],
        cost: &AdditionalCostDefinition,
        preceding_zone_changes: usize,
    ) -> Option<Vec<(ZoneChangeRequest, LastKnownId)>> {
        object_cost::execute(
            &mut DiscardRules {
                engine: self,
                player,
                subject,
                choices,
                cost,
                next_lki: self
                    .state
                    .last_known
                    .len()
                    .checked_add(preceding_zone_changes)?,
            },
            objects,
        )
        .ok()
    }
}

struct DiscardRules<'a> {
    engine: &'a MagicEngine,
    player: PlayerId,
    subject: InFlightSubject,
    choices: &'a StackChoices,
    cost: &'a AdditionalCostDefinition,
    next_lki: usize,
}
impl ObjectCostRules for DiscardRules<'_> {
    type Choice = ObjectReference;
    type Object = ObjectId;
    type Paid = (ZoneChangeRequest, LastKnownId);
    type Error = ();
    fn resolve(&self, choice: &ObjectReference) -> Result<ObjectId, ()> {
        match choice {
            ObjectReference::Live(object) => Ok(*object),
            ObjectReference::LastKnown(_) => Err(()),
        }
    }
    fn eligible(&self, object: &ObjectId) -> Result<(), ()> {
        (if *self.cost == AdditionalCostDefinition::DiscardChosenCard {
            super::super::chosen_discard::eligible(self.engine, self.player, self.subject, *object)
        } else {
            self.engine.additional_cost_object_matches(
                self.player,
                self.subject,
                self.cost,
                *object,
                self.choices,
            )
        })
        .then_some(())
        .ok_or(())
    }
    fn repeated(&self) {}
    fn pay(&mut self, object: &ObjectId) -> Result<Self::Paid, ()> {
        let request = self
            .engine
            .additional_cost_move(*object, self.engine.owner(*object).ok_or(())?)
            .with_reason(ZoneMoveReason::Discard(DiscardCause::Cost));
        let last_known = LastKnownId::from_index(u32::try_from(self.next_lki).map_err(|_| ())?);
        self.next_lki = self.next_lki.checked_add(1).ok_or(())?;
        Ok((request, last_known))
    }
}

pub(super) fn accepts(costs: &[AdditionalCostDefinition]) -> bool {
    super::super::chosen_discard::is_group(costs)
        || matches!(
            costs,
            [AdditionalCostDefinition::DiscardPermanentsOfType { .. }
                | AdditionalCostDefinition::DiscardMatching { .. }]
        )
}

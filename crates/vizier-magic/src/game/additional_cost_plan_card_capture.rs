//! Lock one selected hand card to its paid-cost snapshot.
use super::{
    AdditionalCostDefinition, LastKnownId, MagicEngine, ObjectReference, PlayerId, sacrifice,
};
use crate::game::in_flight::InFlightSubject;

impl MagicEngine {
    pub(super) fn plan_card_capture(
        &self,
        player: PlayerId,
        subject: InFlightSubject,
        objects: &[ObjectReference],
        cost: &AdditionalCostDefinition,
        plan: &mut sacrifice::PlanContext<'_>,
    ) -> Option<()> {
        let (request, last_known): (_, LastKnownId) = match cost {
            AdditionalCostDefinition::DiscardCard { color, nonmatching } => self
                .plan_colored_discard_cost(
                    player,
                    objects,
                    *color,
                    *nonmatching,
                    plan.preceding_zone_changes,
                )?,
            AdditionalCostDefinition::ExileCardFromHand {
                color,
                mana_value_x,
            } => {
                let [ObjectReference::Live(object)] = objects else {
                    return None;
                };
                self.hand_exile_value_matches(*mana_value_x, *object, plan.locked_choices)
                    .then_some(())?;
                self.plan_hand_exile_cost(
                    player,
                    subject,
                    *color,
                    objects,
                    plan.preceding_zone_changes,
                )?
            }
            _ => return None,
        };
        plan.requests.push(vec![request]);
        plan.locked_choices.ordered_objects[0] = ObjectReference::LastKnown(last_known);
        Some(())
    }
}

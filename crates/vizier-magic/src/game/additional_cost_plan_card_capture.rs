//! Lock one selected hand card to its paid-cost snapshot.
use super::super::chosen_discard;
use super::{
    AdditionalCostDefinition, LastKnownId, MagicEngine, ObjectReference, PlayerId, sacrifice,
};
use crate::game::in_flight::InFlightSubject;
use crate::state::ZoneChangeRequest;

impl MagicEngine {
    fn plan_hand_library_top_cost(
        &self,
        player: PlayerId,
        subject: InFlightSubject,
        selected: &[ObjectReference],
    ) -> Option<ZoneChangeRequest> {
        let [ObjectReference::Live(object)] = selected else {
            return None;
        };
        chosen_discard::eligible(self, player, subject, *object).then_some(())?;
        Some(self.additional_cost_library_top_move(*object, self.owner(*object)?))
    }

    pub(super) fn plan_card_capture(
        &self,
        player: PlayerId,
        subject: InFlightSubject,
        objects: &[ObjectReference],
        cost: &AdditionalCostDefinition,
        plan: &mut sacrifice::PlanContext<'_>,
    ) -> Option<()> {
        if *cost == AdditionalCostDefinition::PutHandCardOnLibraryTop {
            // The card goes to a hidden zone and no effect refers to it, so
            // the ability keeps no reference to it (rule 401.2).
            let request = self.plan_hand_library_top_cost(player, subject, objects)?;
            plan.requests.push(vec![request]);
            plan.locked_choices.ordered_objects.remove(0);
            return Some(());
        }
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
                count: 1,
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

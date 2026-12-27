//! Return an unblocked attacker and retain its cost reference as last-known information.
use super::{LastKnownId, MagicEngine, ObjectReference, PlayerId, ZoneChangeRequest};

impl MagicEngine {
    pub(super) fn lock_unblocked_attacker_cost(
        &self,
        player: PlayerId,
        subject: super::super::in_flight::InFlightSubject,
        objects: &[ObjectReference],
        preceding_zone_changes: usize,
        choices: &mut crate::state::StackChoices,
    ) -> Option<ZoneChangeRequest> {
        let (request, last_known) =
            self.plan_unblocked_attacker_cost(player, subject, objects, preceding_zone_changes)?;
        if choices.sneak.is_some() {
            choices.set_sneak_defender(Some(super::super::sneak::capture_defender(
                self, player, objects,
            )?));
        }
        choices.ordered_objects[0] = ObjectReference::LastKnown(last_known);
        Some(request)
    }

    pub(super) fn plan_unblocked_attacker_cost(
        &self,
        player: PlayerId,
        subject: super::super::in_flight::InFlightSubject,
        objects: &[ObjectReference],
        preceding_zone_changes: usize,
    ) -> Option<(ZoneChangeRequest, LastKnownId)> {
        let [ObjectReference::Live(object)] = objects else {
            return None;
        };
        if !self.unblocked_attacker_cost_matches(player, subject, *object) {
            return None;
        }
        let request = self.additional_cost_return_move(*object, self.owner(*object)?);
        let index = self
            .state
            .last_known
            .len()
            .checked_add(preceding_zone_changes)?;
        Some((request, LastKnownId::from_index(u32::try_from(index).ok()?)))
    }
}

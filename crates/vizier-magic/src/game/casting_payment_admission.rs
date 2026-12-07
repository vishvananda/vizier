//! Admission for the alternative-cost elections already announced by a cast.
use super::MagicEngine;
use super::in_flight::InFlightSubject;
use crate::state::StackChoices;
use vizier_core::PlayerId;

impl MagicEngine {
    pub(super) fn has_payable_cast_election(
        &self,
        player: PlayerId,
        subject: InFlightSubject,
        choices: &StackChoices,
    ) -> bool {
        super::bargain::has_payable_election(self, player, subject, choices)
            || super::emerge::elected_is_payable(self, player, subject, choices)
            || super::graveyard_power_cast::has_payable_election(self, player, subject, choices)
    }
}

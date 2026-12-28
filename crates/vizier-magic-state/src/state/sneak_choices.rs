//! Structural validation of sneak's retained announcement and combat defender.
#![forbid(clippy::wildcard_enum_match_arm)]
use super::{
    DefenderRef, GameInstanceId, GameInstanceState, MagicState, StackChoices, StateValidationError,
};

pub const SNEAK_CAST: super::RuleTag = super::RuleTag(70_190);

/// An offered cost is the one alternative cost of its spell (CR 118.9a).
fn offered_alone(choices: &StackChoices) -> bool {
    choices.offered.is_none()
        || (!choices.web_slinging
            && !choices.surged.is_paid()
            && !choices.emerged.is_paid()
            && !choices.evoked
            && choices.prowl == super::ProwlCost::Unpaid
            && choices.spectacle == super::SpectacleCost::Unpaid
            && choices.freerunning == super::FreerunningCost::Unpaid
            && choices.blitzed == super::BlitzCost::Unpaid
            && choices.warped == super::WarpCost::Unpaid
            && choices.dashed == super::DashCost::Unpaid
            && choices.sneak.is_none()
            && choices.collect_evidence().is_none())
}

pub(super) fn valid_shape(choices: &StackChoices) -> bool {
    super::prowl::valid_shape(choices)
        && offered_alone(choices)
        && (!choices.web_slinging
            || (choices.prowl == super::ProwlCost::Unpaid
                && !choices.evoked
                && !choices.surged.is_paid()
                && !choices.emerged.is_paid()
                && choices.blitzed == super::BlitzCost::Unpaid
                && choices.warped == super::WarpCost::Unpaid
                && choices.dashed == super::DashCost::Unpaid
                && choices.freerunning == super::FreerunningCost::Unpaid
                && choices.spectacle == super::SpectacleCost::Unpaid
                && choices.sneak.is_none()
                && choices.collect_evidence().is_none()))
        && (!choices.surged.is_paid()
            || (choices.spectacle == super::SpectacleCost::Unpaid
                && choices.freerunning == super::FreerunningCost::Unpaid
                && !choices.evoked
                && !choices.emerged.is_paid()
                && choices.blitzed == super::BlitzCost::Unpaid
                && choices.warped == super::WarpCost::Unpaid
                && choices.dashed == super::DashCost::Unpaid
                && choices.sneak.is_none()
                && choices.collect_evidence().is_none()))
        && (choices.spectacle == super::SpectacleCost::Unpaid
            || (choices.freerunning == super::FreerunningCost::Unpaid
                && !choices.evoked
                && !choices.emerged.is_paid()
                && choices.blitzed == super::BlitzCost::Unpaid
                && choices.warped == super::WarpCost::Unpaid
                && choices.dashed == super::DashCost::Unpaid
                && choices.sneak.is_none()
                && choices.collect_evidence().is_none()))
        && (!choices.emerged.is_paid()
            || (!choices.evoked
                && choices.blitzed == super::BlitzCost::Unpaid
                && choices.warped == super::WarpCost::Unpaid
                && choices.dashed == super::DashCost::Unpaid
                && choices.freerunning == super::FreerunningCost::Unpaid
                && choices.sneak.is_none()
                && choices.collect_evidence().is_none()))
        && (choices.freerunning == super::FreerunningCost::Unpaid
            || (!choices.evoked
                && choices.warped == super::WarpCost::Unpaid
                && choices.blitzed == super::BlitzCost::Unpaid
                && choices.dashed == super::DashCost::Unpaid
                && choices.sneak.is_none()
                && choices.collect_evidence().is_none()))
        && (choices.blitzed == super::BlitzCost::Unpaid
            || (!choices.evoked
                && choices.warped == super::WarpCost::Unpaid
                && choices.freerunning == crate::state::FreerunningCost::Unpaid
                && choices.dashed == super::DashCost::Unpaid
                && choices.sneak.is_none()))
        && (choices.freerunning == crate::state::FreerunningCost::Unpaid
            && choices.dashed == crate::state::DashCost::Unpaid
            || (!choices.evoked
                && choices.warped == super::WarpCost::Unpaid
                && choices.sneak.is_none()))
        && (choices.sneak_defender().is_none() || choices.sneak.is_some())
        && (choices.sneak.is_none()
            || (!choices.evoked && choices.warped == super::WarpCost::Unpaid))
}

pub(super) fn validate_defender(
    state: &MagicState,
    game_id: GameInstanceId,
    game: &GameInstanceState,
    choices: &StackChoices,
) -> Result<(), StateValidationError> {
    let Some((defender, player)) = choices.sneak_defender() else {
        return Ok(());
    };
    if !game.players.contains_key(player) {
        return Err(StateValidationError::InvalidTargets);
    }
    match defender {
        DefenderRef::Player(defender) => {
            if defender != player {
                return Err(StateValidationError::InvalidTargets);
            }
        }
        DefenderRef::Planeswalker(object) | DefenderRef::Battle(object) => {
            super::validate::validate_object_reference(state, game_id, object)?;
        }
    }
    Ok(())
}

#[cfg(any(test, feature = "test-support"))]
pub fn assert_sneak_choices_contract() {
    tests::retained_defender_requires_a_single_alternative_election();
}

#[cfg(any(test, feature = "test-support"))]
mod tests {
    use super::{DefenderRef, StackChoices};
    use crate::state::{SneakCostElection, validate_stack_choices};
    use vizier_core::PlayerId;

    #[cfg_attr(test, test)]
    pub(super) fn retained_defender_requires_a_single_alternative_election() {
        let mut choices = StackChoices::default();
        choices.set_sneak_defender(Some((DefenderRef::Player(PlayerId(2)), PlayerId(2))));
        assert!(validate_stack_choices(&choices).is_err());
        choices.sneak = Some(SneakCostElection);
        assert!(validate_stack_choices(&choices).is_ok());
        choices.evoked = true;
        assert!(validate_stack_choices(&choices).is_err());
    }
}

#[cfg(test)]
#[test]
fn web_slinging_and_prowl_cannot_share_an_alternative_cost_election() {
    let mut choices = StackChoices {
        web_slinging: true,
        ..Default::default()
    };
    assert!(valid_shape(&choices));
    choices.prowl = super::ProwlCost::Paid;
    assert!(!valid_shape(&choices));
    choices.web_slinging = false;
    assert!(valid_shape(&choices));
}

#[cfg(test)]
#[test]
fn surge_and_spectacle_cannot_share_an_alternative_cost_election() {
    let surge = StackChoices {
        surged: super::SurgeCost::Paid,
        ..Default::default()
    };
    let spectacle = StackChoices {
        spectacle: super::SpectacleCost::Paid,
        ..Default::default()
    };
    assert!(valid_shape(&surge));
    assert!(valid_shape(&spectacle));
    assert!(!valid_shape(&StackChoices {
        spectacle: super::SpectacleCost::Paid,
        ..surge
    }));
}

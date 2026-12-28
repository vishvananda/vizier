/// Whether this spell elected its printed prowl alternative cost.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum ProwlCost {
    #[default]
    Unpaid,
    Paid,
}

/// Alternative costs cannot be combined (CR 118.9a).
pub(super) fn valid_shape(choices: &super::StackChoices) -> bool {
    choices.prowl == ProwlCost::Unpaid
        || (!choices.surged.is_paid()
            && !choices.emerged.is_paid()
            && !choices.evoked
            && choices.spectacle == super::SpectacleCost::Unpaid
            && choices.freerunning == super::FreerunningCost::Unpaid
            && choices.blitzed == super::BlitzCost::Unpaid
            && choices.warped == super::WarpCost::Unpaid
            && choices.dashed == super::DashCost::Unpaid
            && choices.sneak.is_none()
            && choices.collect_evidence().is_none())
}

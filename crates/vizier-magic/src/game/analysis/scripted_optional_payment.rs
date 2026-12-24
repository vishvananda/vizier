//! Script bindings for elective additional costs, through issued payment offers.
#![forbid(clippy::wildcard_enum_match_arm)]
use super::{Kind, SimulationError};
use crate::ManaPaymentChoice;

pub(super) fn election(choice: &ManaPaymentChoice) -> Result<Kind, SimulationError> {
    match choice {
        ManaPaymentChoice::Teamwork => Ok(Kind::Teamwork),
        ManaPaymentChoice::Bargain => Ok(Kind::Bargain),
        ManaPaymentChoice::Kick => Ok(Kind::Kick),
        ManaPaymentChoice::KickSecond => Ok(Kind::KickSecond),
        ManaPaymentChoice::Buyback => Ok(Kind::Buyback),
        ManaPaymentChoice::Pay(_)
        | ManaPaymentChoice::AutoPay { .. }
        | ManaPaymentChoice::Splice { .. }
        | ManaPaymentChoice::PayLife
        | ManaPaymentChoice::Replicate { .. }
        | ManaPaymentChoice::Assist { .. }
        | ManaPaymentChoice::Contribute { .. }
        | ManaPaymentChoice::Cancel => Err(SimulationError::InvalidAction),
    }
}

//! Stable wire values for the second kicker election; unknown values are
//! refused, and so is a second kicker on a spell that was not kicked.
#![forbid(clippy::wildcard_enum_match_arm)]
use super::{WireError, WireErrorKind};
use vizier_magic::state::SecondKickerPayment;

pub(super) const fn encode(value: SecondKickerPayment) -> u32 {
    match value {
        SecondKickerPayment::Unpaid => 0,
        SecondKickerPayment::Paid => 1,
    }
}

pub(super) fn decode(value: u32, times_kicked: u32) -> Result<SecondKickerPayment, WireError> {
    match value {
        0 => Ok(SecondKickerPayment::Unpaid),
        1 if times_kicked > 0 => Ok(SecondKickerPayment::Paid),
        _ => Err(WireError::new(
            WireErrorKind::UnknownTag,
            "stack_choices.second_kicker",
        )),
    }
}

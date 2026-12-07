//! Stable emerge election tags at execution and recipient boundaries.
#![forbid(clippy::wildcard_enum_match_arm)]
use super::{WireError, WireErrorKind};
use vizier_magic::state::EmergeCost;
pub(super) const fn encode(value: EmergeCost) -> u32 {
    match value {
        EmergeCost::Unpaid => 0,
        EmergeCost::Paid => 1,
    }
}
pub(super) fn decode(value: u32) -> Result<EmergeCost, WireError> {
    match value {
        0 => Ok(EmergeCost::Unpaid),
        1 => Ok(EmergeCost::Paid),
        _ => Err(WireError::new(
            WireErrorKind::UnknownTag,
            "stack_choices.emerged",
        )),
    }
}

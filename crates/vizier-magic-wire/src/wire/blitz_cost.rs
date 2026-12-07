//! Stable wire values for dash cost election; unknown values are refused.
#![forbid(clippy::wildcard_enum_match_arm)]
use super::{WireError, WireErrorKind};
use vizier_magic::state::BlitzCost;
pub(super) const fn encode(value: BlitzCost) -> u32 {
    match value {
        BlitzCost::Unpaid => 0,
        BlitzCost::Paid => 1,
    }
}
pub(super) fn decode(value: u32) -> Result<BlitzCost, WireError> {
    match value {
        0 => Ok(BlitzCost::Unpaid),
        1 => Ok(BlitzCost::Paid),
        _ => Err(WireError::new(
            WireErrorKind::UnknownTag,
            "stack_choices.blitzed",
        )),
    }
}

//! Stable wire values for dash cost election; unknown values are refused.
#![forbid(clippy::wildcard_enum_match_arm)]
use super::{WireError, WireErrorKind};
use vizier_magic::state::DashCost;
pub(super) const fn encode(value: DashCost) -> u32 {
    match value {
        DashCost::Unpaid => 0,
        DashCost::Paid => 1,
    }
}
pub(super) fn decode(value: u32) -> Result<DashCost, WireError> {
    match value {
        0 => Ok(DashCost::Unpaid),
        1 => Ok(DashCost::Paid),
        _ => Err(WireError::new(
            WireErrorKind::UnknownTag,
            "stack_choices.dashed",
        )),
    }
}

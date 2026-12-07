//! Stable surge election tags at execution and recipient boundaries.
#![forbid(clippy::wildcard_enum_match_arm)]
use super::{WireError, WireErrorKind};
use vizier_magic::state::SurgeCost;
pub(super) const fn encode(value: SurgeCost) -> u32 {
    match value {
        SurgeCost::Unpaid => 0,
        SurgeCost::Paid => 1,
    }
}
pub(super) fn decode(value: u32) -> Result<SurgeCost, WireError> {
    match value {
        0 => Ok(SurgeCost::Unpaid),
        1 => Ok(SurgeCost::Paid),
        _ => Err(WireError::new(
            WireErrorKind::UnknownTag,
            "stack_choices.surged",
        )),
    }
}

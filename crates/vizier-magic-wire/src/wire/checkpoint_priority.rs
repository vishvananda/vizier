//! Decode the retained priority grant cause without changing checkpoint tags.
use super::{PriorityGrantCause, WireError, WireErrorKind};

pub(super) fn decode_priority_cause(value: u32) -> Result<PriorityGrantCause, WireError> {
    match value {
        0 => Ok(PriorityGrantCause::TurnBoundary),
        1 => Ok(PriorityGrantCause::ActionCommitted),
        2 => Ok(PriorityGrantCause::StackChanged),
        3 => Ok(PriorityGrantCause::ObjectResolved),
        4 => Ok(PriorityGrantCause::DecisionCompleted),
        _ => Err(WireError::new(
            WireErrorKind::InvalidEnum,
            "checkpoint.last_priority_grant_cause",
        )),
    }
}

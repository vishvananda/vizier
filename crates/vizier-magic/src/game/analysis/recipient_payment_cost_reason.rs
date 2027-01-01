#![forbid(clippy::wildcard_enum_match_arm)]
//! Cost comparison admits only production cost reasons, never resolution sacrifices.
use crate::state::{DiscardCause, ZoneMoveReason};

pub(super) fn tag(reason: ZoneMoveReason) -> Option<u8> {
    match reason {
        ZoneMoveReason::Ordinary => Some(1),
        ZoneMoveReason::Sacrifice => Some(2),
        ZoneMoveReason::Mill => Some(5),
        ZoneMoveReason::DeclinedMadness => Some(6),
        ZoneMoveReason::Discard(DiscardCause::Cost) => Some(3),
        ZoneMoveReason::Discard(DiscardCause::Cycling) => Some(4),
        ZoneMoveReason::Discard(DiscardCause::Effect | DiscardCause::TurnBased)
        | ZoneMoveReason::RetainedDraw
        | ZoneMoveReason::Exploit(_) => None,
    }
}

//! Facts of a scope that the frame of an ability fixes.

use super::{Frame, Resolution};

/// What kind of resolution the frame lowers.
pub(super) fn frame_resolution(frame: Frame, modal: bool) -> Resolution {
    match (frame, modal) {
        (_, true) => Resolution::Other,
        (Frame::Spell, false) => Resolution::Spell,
        (Frame::Activated { .. }, false) => Resolution::Activated,
        (
            Frame::Triggered { .. }
            | Frame::AuraSuccessor
            | Frame::SourceDeparture { .. }
            | Frame::ObservedDeparture,
            false,
        ) => Resolution::Triggered,
    }
}

/// The parent that a delayed trigger of this frame has.
pub(super) fn frame_parent(frame: Frame, modal: bool) -> super::super::delayed::general::Parent {
    if let Frame::Triggered {
        schedule_parent, ..
    } = frame
        && !modal
    {
        schedule_parent
    } else if !modal
        && matches!(
            frame,
            Frame::SourceDeparture {
                battlefield: true,
                ..
            }
        )
    {
        super::super::delayed::general::Parent::SourceMayLeave
    } else {
        super::super::delayed::general::Parent::Unproved
    }
}

/// The zone of the card that the event of this frame moved.
pub(super) fn successor_zone_of(frame: Frame, modal: bool) -> Option<crate::AbilityZone> {
    if modal {
        None
    } else if let Frame::Triggered {
        event_successor_zone,
        ..
    } = frame
    {
        event_successor_zone
    } else if let Frame::SourceDeparture { successor_zone, .. } = frame {
        successor_zone
    } else {
        None
    }
}

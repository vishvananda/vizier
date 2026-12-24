//! Capture tags that keep the continuous effects of one ability apart.
//!
//! An effect is created from the whole contribution list of its ability, and
//! a contribution whose affected capture is absent creates nothing. Each
//! creation after the first therefore captures its subject and values in its
//! own range of tags. The first creation keeps the tags below the ranges.

use vizier_rules::{CaptureKind, CaptureSpec, Program, ValueType};

use crate::StaticOperation;

const BASE: u16 = 0x1000;
const STRIDE: u16 = 0x100;

/// The number of creations that one ability can tell apart.
pub const CONTINUOUS_GROUPS: u16 = 32;

/// The creation that reads or writes this capture. The first creation is 0,
/// and so is every capture that no later creation owns.
#[must_use]
pub fn continuous_group(tag: u16) -> u16 {
    if (BASE..BASE + STRIDE * (CONTINUOUS_GROUPS - 1)).contains(&tag) {
        (tag - BASE) / STRIDE + 1
    } else {
        0
    }
}

/// The affected capture tag of a creation. Its values follow it.
#[must_use]
pub fn continuous_group_tag(group: u16) -> Option<u16> {
    match group {
        0 => Some(0),
        group if group < CONTINUOUS_GROUPS => Some(BASE + STRIDE * (group - 1)),
        _ => None,
    }
}

/// The one capture of a granted ability: the recipient of its creation, in
/// the tag range of that creation.
#[must_use]
pub fn grant_recipient(capture: CaptureSpec) -> bool {
    continuous_group_tag(continuous_group(capture.tag)) == Some(capture.tag)
        && matches!(
            (capture.kind, capture.value_type),
            (CaptureKind::LockedTarget, ValueType::Target)
                | (CaptureKind::SourceAtCreation, ValueType::Object)
        )
}

/// The capture that names the object a contribution affects. A contribution
/// without one is created by every creation of its ability.
#[must_use]
pub fn affected_capture(program: &Program) -> Option<u16> {
    let operation = crate::decode_static_operation(program).ok()?;
    // A rule on a described group names no object. Its creation capture
    // keeps it with its own creation.
    if let StaticOperation::CantBeBlocked { target_capture }
    | StaticOperation::CantBeRegenerated { target_capture }
    | StaticOperation::RuleMatching {
        creation_capture: target_capture,
        ..
    }
    | StaticOperation::PlayerRule {
        creation_capture: target_capture,
    } = &operation
    {
        return Some(*target_capture);
    }
    operation
        .characteristic_target_capture_for_program(program)
        .ok()
        .flatten()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn each_range_names_one_creation() {
        for group in 0..CONTINUOUS_GROUPS {
            let tag = continuous_group_tag(group).unwrap();
            assert_eq!(continuous_group(tag), group);
            assert_eq!(continuous_group(tag + 3), group);
        }
        assert_eq!(continuous_group_tag(CONTINUOUS_GROUPS), None);
        for tag in [0, 4, 7, 0x0fff, 0x8000, 0xfffd] {
            assert_eq!(continuous_group(tag), 0, "{tag:#x}");
        }
    }
}

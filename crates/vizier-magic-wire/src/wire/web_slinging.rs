//! Checked election tag at both authoritative and recipient boundaries.
#![forbid(clippy::wildcard_enum_match_arm)]
pub(super) fn decode(tag: u32) -> Result<bool, super::WireError> {
    match tag {
        0 => Ok(false),
        1 => Ok(true),
        _ => Err(super::WireError::new(
            super::WireErrorKind::UnknownTag,
            "stack_choices.web_slinging",
        )),
    }
}

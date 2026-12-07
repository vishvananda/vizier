use super::{FrameError, FrameErrorKind, core};

pub(super) fn required_positive_command(
    value: Option<&core::ClientCommandId>,
) -> Result<(), FrameError> {
    if required_ref(value, "command_id")?.value == 0 {
        Err(FrameError::new(
            FrameErrorKind::InvalidCommandId,
            "command ID must be positive",
        ))
    } else {
        Ok(())
    }
}

pub(super) fn validate_meta(
    envelope_match: Option<&core::MatchId>,
    meta: Option<&core::CommandMeta>,
) -> Result<(), FrameError> {
    let meta = required_ref(meta, "command meta")?;
    let meta_match = required(&meta.match_id, "meta.match_id")?;
    if Some(meta_match) != envelope_match {
        return Err(FrameError::new(
            FrameErrorKind::WrongMatch,
            "envelope and command match IDs differ",
        ));
    }
    if required(&meta.command_id, "meta.command_id")?.value == 0 {
        return Err(FrameError::new(
            FrameErrorKind::InvalidCommandId,
            "command ID must be positive",
        ));
    }
    if required(&meta.actor, "meta.actor")?.value == 0 {
        return Err(FrameError::new(
            FrameErrorKind::InvalidActor,
            "actor must be positive",
        ));
    }
    if required(&meta.player, "meta.player")?.value == 0 {
        return Err(FrameError::new(
            FrameErrorKind::InvalidPlayer,
            "player must be positive",
        ));
    }
    required(&meta.base_revision, "meta.base_revision")?;
    Ok(())
}

#[expect(
    clippy::ref_option,
    reason = "generated Protobuf presence fields are Option values validated by reference"
)]
pub(super) fn required<'a, T>(value: &'a Option<T>, field: &str) -> Result<&'a T, FrameError> {
    value.as_ref().ok_or_else(|| {
        FrameError::new(FrameErrorKind::MissingField, format!("{field} is required"))
    })
}

pub(super) fn required_ref<'a, T>(value: Option<&'a T>, field: &str) -> Result<&'a T, FrameError> {
    value.ok_or_else(|| {
        FrameError::new(FrameErrorKind::MissingField, format!("{field} is required"))
    })
}

pub(super) fn exact_bytes(value: &[u8], length: usize, field: &str) -> Result<(), FrameError> {
    if value.len() != length {
        return Err(FrameError::new(
            FrameErrorKind::InvalidLength,
            format!("{field} must contain exactly {length} bytes"),
        ));
    }
    Ok(())
}

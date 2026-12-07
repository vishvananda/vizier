use super::{FrameError, FrameErrorKind, invalid, text};

pub(super) fn validate_presentation(
    printing_id: Option<&str>,
    finish_id: Option<&str>,
    field: &'static str,
) -> Result<(), FrameError> {
    match (printing_id, finish_id) {
        (None, None) => Ok(()),
        (Some(printing_id), Some(finish_id)) => {
            text(printing_id, field)?;
            text(finish_id, field)
        }
        _ => invalid(FrameErrorKind::InvalidShape, field),
    }
}

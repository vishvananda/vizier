use super::{CharacteristicError, CurrentCharacteristics};
use vizier_content_magic::ColorSet;
use vizier_core::ObjectId;
/// Replace the target's complete color set with the union of chosen values.
pub(super) fn set_captured(
    captures: &[crate::state::TypedValue],
    object: ObjectId,
    current: &mut CurrentCharacteristics,
    target_capture: usize,
    color_captures: [usize; 5],
) -> Result<(), CharacteristicError> {
    if super::captures::captured_object(captures, target_capture)? != object {
        return Ok(());
    }
    let mut colors = ColorSet::default();
    for index in color_captures {
        let color = super::captures::captured_color(captures, index)?;
        colors =
            ColorSet::from_bits(colors.bits() | super::captures::singleton_color(color)?.bits())
                .map_err(|_| CharacteristicError::InvalidEffectCapture)?;
    }
    current.colors = colors;
    Ok(())
}

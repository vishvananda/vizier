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
    current.colors = captured_set(captures, ColorSet::default(), color_captures)?;
    Ok(())
}

pub(super) fn add_captured(
    captures: &[crate::state::TypedValue],
    object: ObjectId,
    current: &mut CurrentCharacteristics,
    target_capture: usize,
    color_captures: [usize; 5],
) -> Result<(), CharacteristicError> {
    if super::captures::captured_object(captures, target_capture)? != object {
        return Ok(());
    }
    current.colors = captured_set(captures, current.colors, color_captures)?;
    Ok(())
}

fn captured_set(
    captures: &[crate::state::TypedValue],
    mut colors: ColorSet,
    color_captures: [usize; 5],
) -> Result<ColorSet, CharacteristicError> {
    for index in color_captures {
        let color = super::captures::captured_color(captures, index)?;
        colors =
            ColorSet::from_bits(colors.bits() | super::captures::singleton_color(color)?.bits())
                .map_err(|_| CharacteristicError::InvalidEffectCapture)?;
    }
    Ok(colors)
}

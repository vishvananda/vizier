//! Scalar operands of static restrictions.
use super::{BasicLandType, ManaColor, StaticRestrictionError};
pub(super) fn decode_mana_color(value: i64) -> Result<ManaColor, StaticRestrictionError> {
    [
        ManaColor::White,
        ManaColor::Blue,
        ManaColor::Black,
        ManaColor::Red,
        ManaColor::Green,
        ManaColor::Colorless,
    ]
    .into_iter()
    .find(|color| i64::from(color.runtime_bit()) == value)
    .ok_or(StaticRestrictionError)
}

pub(super) fn decode_mana_colors(value: i64) -> Result<Vec<ManaColor>, StaticRestrictionError> {
    let mask = u8::try_from(value).map_err(|_| StaticRestrictionError)?;
    let colors = [
        ManaColor::White,
        ManaColor::Blue,
        ManaColor::Black,
        ManaColor::Red,
        ManaColor::Green,
    ]
    .into_iter()
    .filter(|color| mask & color.runtime_bit() != 0)
    .collect::<Vec<_>>();
    let known = colors
        .iter()
        .fold(0_u8, |known, color| known | color.runtime_bit());
    (mask != 0 && mask == known)
        .then_some(colors)
        .ok_or(StaticRestrictionError)
}

pub(super) fn basic_land_type(value: i64) -> Result<BasicLandType, StaticRestrictionError> {
    BasicLandType::ALL
        .into_iter()
        .find(|land_type| i64::from(land_type.runtime_bit()) == value)
        .ok_or(StaticRestrictionError)
}

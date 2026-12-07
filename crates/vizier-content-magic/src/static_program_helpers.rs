use super::StaticProgramError;
use crate::{BasicLandType, GrantedKeyword, ManaColor};

pub(super) fn basic_land_type(value: i64) -> Result<BasicLandType, StaticProgramError> {
    BasicLandType::ALL
        .into_iter()
        .find(|land_type| i64::from(land_type.runtime_bit()) == value)
        .ok_or(StaticProgramError)
}

pub(super) fn permanent_type_from_runtime_bit(value: i64) -> Option<crate::PermanentType> {
    crate::PermanentType::ALL
        .into_iter()
        .find(|permanent_type| i64::from(permanent_type.runtime_bit()) == value)
}

pub(super) fn granted_keyword(value: i64) -> Result<GrantedKeyword, StaticProgramError> {
    GrantedKeyword::from_runtime_tag(value).ok_or(StaticProgramError)
}

pub(super) fn protection_color(value: i64) -> Result<ManaColor, StaticProgramError> {
    match value {
        0 => Ok(ManaColor::White),
        1 => Ok(ManaColor::Blue),
        2 => Ok(ManaColor::Black),
        3 => Ok(ManaColor::Red),
        4 => Ok(ManaColor::Green),
        _ => Err(StaticProgramError),
    }
}

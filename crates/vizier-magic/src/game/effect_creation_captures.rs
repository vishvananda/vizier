use super::{Color, EngineFault, PlayerId, ProgramCapture, ProgramCaptureValue, TargetRef};

pub(super) fn captured_int(captures: &[ProgramCapture], tag: u16) -> Result<i64, EngineFault> {
    captures
        .iter()
        .find(|capture| capture.tag == tag)
        .and_then(|capture| match capture.value {
            ProgramCaptureValue::Int(value) => Some(value),
            ProgramCaptureValue::Ability(_)
            | ProgramCaptureValue::CreatureType(_)
            | ProgramCaptureValue::Color(_)
            | ProgramCaptureValue::CardName(_)
            | ProgramCaptureValue::BasicLandType(_)
            | ProgramCaptureValue::ObjectSet(_)
            | ProgramCaptureValue::Object(_)
            | ProgramCaptureValue::Target(_) => None,
        })
        .ok_or(EngineFault::Characteristics)
}

/// The basic land type of a capture: the word that a resolving player chose,
/// or the bit that a printed type compiles to.
pub(super) fn captured_basic_land_type(
    captures: &[ProgramCapture],
    tag: u16,
) -> Result<vizier_content_magic::BasicLandType, EngineFault> {
    captures
        .iter()
        .find(|capture| capture.tag == tag)
        .and_then(|capture| match capture.value {
            ProgramCaptureValue::BasicLandType(land_type) => Some(land_type),
            ProgramCaptureValue::Int(value) => vizier_content_magic::BasicLandType::ALL
                .into_iter()
                .find(|land_type| i64::from(land_type.runtime_bit()) == value),
            ProgramCaptureValue::Ability(_)
            | ProgramCaptureValue::CreatureType(_)
            | ProgramCaptureValue::Color(_)
            | ProgramCaptureValue::CardName(_)
            | ProgramCaptureValue::ObjectSet(_)
            | ProgramCaptureValue::Object(_)
            | ProgramCaptureValue::Target(_) => None,
        })
        .ok_or(EngineFault::Characteristics)
}

pub(super) fn captured_color(captures: &[ProgramCapture], tag: u16) -> Result<Color, EngineFault> {
    let value = captures
        .iter()
        .find(|capture| capture.tag == tag)
        .map(|capture| &capture.value)
        .ok_or(EngineFault::Characteristics)?;
    let ordinal = match value {
        ProgramCaptureValue::Color(color) => return Ok(*color),
        ProgramCaptureValue::Int(value) => *value,
        ProgramCaptureValue::Ability(_)
        | ProgramCaptureValue::CardName(_)
        | ProgramCaptureValue::CreatureType(_)
        | ProgramCaptureValue::BasicLandType(_)
        | ProgramCaptureValue::ObjectSet(_)
        | ProgramCaptureValue::Object(_)
        | ProgramCaptureValue::Target(_) => return Err(EngineFault::Characteristics),
    };
    match ordinal {
        0 => Ok(Color::White),
        1 => Ok(Color::Blue),
        2 => Ok(Color::Black),
        3 => Ok(Color::Red),
        4 => Ok(Color::Green),
        _ => Err(EngineFault::Characteristics),
    }
}

pub(super) fn captured_player(
    captures: &[ProgramCapture],
    tag: u16,
) -> Result<PlayerId, EngineFault> {
    captures
        .iter()
        .find(|capture| capture.tag == tag)
        .and_then(|capture| match capture.value {
            ProgramCaptureValue::Target(TargetRef::Player(player)) => Some(player),
            ProgramCaptureValue::Ability(_)
            | ProgramCaptureValue::CreatureType(_)
            | ProgramCaptureValue::Color(_)
            | ProgramCaptureValue::CardName(_)
            | ProgramCaptureValue::BasicLandType(_)
            | ProgramCaptureValue::Int(_)
            | ProgramCaptureValue::ObjectSet(_)
            | ProgramCaptureValue::Object(_)
            | ProgramCaptureValue::Target(TargetRef::Object(_) | TargetRef::Team(_)) => None,
        })
        .ok_or(EngineFault::Characteristics)
}

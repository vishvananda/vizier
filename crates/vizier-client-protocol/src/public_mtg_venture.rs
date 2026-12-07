//! Public venture choices contain diagram identities, never host objects.
#![forbid(clippy::wildcard_enum_match_arm)]
use super::{FrameError, FrameErrorKind, bounded, invalid, mtg, required};

pub(super) fn validate(request: &mtg::VentureSelectionRequest) -> Result<(), FrameError> {
    bounded(request.options.len(), "venture.options")?;
    if request.options.is_empty()
        || request
            .options
            .iter()
            .enumerate()
            .any(|(i, option)| request.options[..i].contains(option))
    {
        return invalid(FrameErrorKind::InvalidShape, "venture.options");
    }
    for option in &request.options {
        match required(option.kind.as_ref(), "venture.option")? {
            mtg::venture_option::Kind::Dungeon(_) => {}
            mtg::venture_option::Kind::Room(room) => {
                if *room > u32::from(u16::MAX) {
                    return invalid(FrameErrorKind::InvalidShape, "venture.room");
                }
            }
        }
    }
    Ok(())
}
/// A public visit refers to the command-zone source projected in the same view.
pub(super) fn validate_progress(value: &mtg::VisibleDungeonProgress) -> Result<(), FrameError> {
    bounded(value.completed.len(), "dungeon.completed")?;
    if let Some(visit) = &value.visit {
        if visit.source == 0 {
            return invalid(FrameErrorKind::InvalidShape, "dungeon.source");
        }
        required(visit.definition.as_ref(), "dungeon.definition")?;
        if visit.room > u32::from(u16::MAX) {
            return invalid(FrameErrorKind::InvalidShape, "dungeon.room");
        }
    }
    Ok(())
}

pub(crate) fn validate_answer(value: &mtg::VentureSelectionDecision) -> Result<(), FrameError> {
    required(value.decision.as_ref(), "venture.decision")?;
    let option = required(value.option.as_ref(), "venture.option")?;
    validate(&mtg::VentureSelectionRequest {
        options: vec![*option],
    })
}

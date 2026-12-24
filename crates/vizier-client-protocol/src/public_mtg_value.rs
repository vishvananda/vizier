#![forbid(clippy::wildcard_enum_match_arm)]

use super::{
    BTreeSet, FrameError, FrameErrorKind, bounded, enum_value, invalid, mtg, positive_u64,
    required, text, view_handle,
};

fn validate_decision_value(value: mtg::DecisionValue) -> Result<(u8, u32), FrameError> {
    match required(value.kind.as_ref(), "value_choice.value.kind")? {
        mtg::decision_value::Kind::VoteOption(index) => {
            if *index >= 63 {
                return invalid(FrameErrorKind::InvalidShape, "vote.option");
            }
            Ok((4, *index))
        }
        mtg::decision_value::Kind::CreatureType(subtype) => Ok((3, subtype.value)),
        mtg::decision_value::Kind::CounterKind(counter) => Ok((6, counter.value)),
        mtg::decision_value::Kind::Player(player) => Ok((7, player.value)),
        mtg::decision_value::Kind::LandType(land_type) => {
            if enum_value::<mtg::LandType>(*land_type, "value_choice.land_type")?
                == mtg::LandType::Unspecified
            {
                return invalid(FrameErrorKind::InvalidShape, "value_choice.land_type");
            }
            Ok((
                5,
                u32::try_from(*land_type).map_err(|_| {
                    FrameError::new(FrameErrorKind::InvalidShape, "value_choice.land_type")
                })?,
            ))
        }
        mtg::decision_value::Kind::CardName(name) => Ok((1, name.value)),
        mtg::decision_value::Kind::Color(color) => {
            if enum_value::<mtg::Color>(*color, "value_choice.color")? == mtg::Color::Unspecified {
                return invalid(FrameErrorKind::InvalidShape, "value_choice.color");
            }
            Ok((
                2,
                u32::try_from(*color).map_err(|_| {
                    FrameError::new(FrameErrorKind::InvalidShape, "value_choice.color")
                })?,
            ))
        }
    }
}
pub(super) fn validate_value_request(value: &mtg::ValueSelectionRequest) -> Result<(), FrameError> {
    bounded(value.candidates.len(), "value_choice.candidates")?;
    if value.candidates.is_empty() {
        return invalid(FrameErrorKind::EmptyCollection, "value_choice.candidates");
    }
    if value.labels.len() != value.candidates.len() {
        return invalid(FrameErrorKind::InvalidShape, "value_choice.labels");
    }
    for label in &value.labels {
        text(label, "value_choice.label")?;
    }
    let mut unique = BTreeSet::new();
    let mut domain = None;
    for candidate in &value.candidates {
        let key = validate_decision_value(*candidate)?;
        if domain.is_some_and(|domain| domain != key.0) || !unique.insert(key) {
            return invalid(FrameErrorKind::InvalidShape, "value_choice.candidates");
        }
        domain = Some(key.0);
    }
    Ok(())
}
pub(crate) fn validate_value_answer(value: &mtg::ValueSelectionDecision) -> Result<(), FrameError> {
    positive_u64(
        required(value.decision.as_ref(), "value_choice.decision")?.value,
        "value_choice.decision",
    )?;
    positive_u64(value.decision_revision, "value_choice.revision")?;
    validate_decision_value(*required(value.value.as_ref(), "value_choice.value")?).map(drop)
}

pub(crate) fn validate_object_answer(
    value: &mtg::ObjectSelectionDecision,
) -> Result<(), FrameError> {
    positive_u64(
        required(value.decision.as_ref(), "object_choice.decision")?.value,
        "object_choice.decision",
    )?;
    positive_u64(value.decision_revision, "object_choice.revision")?;
    view_handle(value.object.as_ref(), "object_choice.object").map(drop)
}

pub(crate) fn validate_tap_state_answer(
    value: &mtg::TapStateSelectionDecision,
) -> Result<(), FrameError> {
    positive_u64(
        required(value.decision.as_ref(), "tap_state.decision")?.value,
        "tap_state.decision",
    )?;
    positive_u64(value.decision_revision, "tap_state.revision")?;
    match enum_value::<mtg::TapState>(value.state, "tap_state.state")? {
        mtg::TapState::Tapped | mtg::TapState::Untapped => Ok(()),
        mtg::TapState::Unspecified => invalid(FrameErrorKind::InvalidShape, "tap_state.state"),
    }
}

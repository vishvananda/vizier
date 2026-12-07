//! Closed wire tags for the conditional cleanup sacrifice's announcement fact.
#![forbid(clippy::wildcard_enum_match_arm)]
pub(super) fn decode(value: u32) -> Result<vizier_magic::state::CastTiming, super::WireError> {
    match value {
        0 => Ok(vizier_magic::state::CastTiming::Sorcery),
        1 => Ok(vizier_magic::state::CastTiming::OutsideSorcery),
        _ => Err(super::WireError::new(
            super::WireErrorKind::InvalidDomain,
            "choices.cast_outside_sorcery_timing",
        )),
    }
}

pub(super) fn encode(value: vizier_magic::state::CastTiming) -> u32 {
    match value {
        vizier_magic::state::CastTiming::Sorcery => 0,
        vizier_magic::state::CastTiming::OutsideSorcery => 1,
    }
}

#[cfg(test)]
pub(crate) mod tests {
    use crate::wire::object::{decode_choices_for_execution, encode_choices_for_execution};
    pub(crate) fn casting_timing_roundtrips_and_refuses_unknown_tags() {
        for timing in [
            vizier_magic::state::CastTiming::Sorcery,
            vizier_magic::state::CastTiming::OutsideSorcery,
        ] {
            let choices = vizier_magic::state::StackChoices {
                cast_outside_sorcery_timing: timing,
                ..Default::default()
            };
            assert_eq!(
                decode_choices_for_execution(encode_choices_for_execution(&choices)).unwrap(),
                choices
            );
        }
        for value in [2, 256, u32::MAX] {
            let mut encoded =
                encode_choices_for_execution(&vizier_magic::state::StackChoices::default());
            encoded.cast_outside_sorcery_timing = value;
            assert!(decode_choices_for_execution(encoded).is_err());
            assert!(super::decode(value).is_err());
        }
    }
}

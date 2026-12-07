//! Stable wire values for spectacle cost election; unknown values are refused.
#![forbid(clippy::wildcard_enum_match_arm)]
use super::{WireError, WireErrorKind};
use vizier_magic::state::SpectacleCost;
pub(super) const fn encode(value: SpectacleCost) -> u32 {
    match value {
        SpectacleCost::Unpaid => 0,
        SpectacleCost::Paid => 1,
    }
}
pub(super) fn decode(value: u32) -> Result<SpectacleCost, WireError> {
    match value {
        0 => Ok(SpectacleCost::Unpaid),
        1 => Ok(SpectacleCost::Paid),
        _ => Err(WireError::new(
            WireErrorKind::UnknownTag,
            "stack_choices.spectacle",
        )),
    }
}

#[cfg(test)]
pub(super) mod tests {
    use super::*;
    pub(crate) fn election_roundtrips_and_refuses_unknown_tags() {
        for election in [SpectacleCost::Unpaid, SpectacleCost::Paid] {
            assert_eq!(decode(encode(election)).unwrap(), election);
            let choices = vizier_magic::state::StackChoices {
                spectacle: election,
                ..Default::default()
            };
            assert_eq!(
                crate::wire::object::decode_choices(crate::wire::object::encode_choices(&choices))
                    .unwrap(),
                choices
            );
        }
        for tag in [2, 23, u32::MAX] {
            assert!(decode(tag).is_err());
            let mut encoded =
                crate::wire::object::encode_choices(&vizier_magic::state::StackChoices::default());
            encoded.spectacle = tag;
            assert!(crate::wire::object::decode_choices(encoded).is_err());
        }
    }
}

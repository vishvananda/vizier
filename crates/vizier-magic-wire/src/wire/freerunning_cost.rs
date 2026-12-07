//! Stable wire values for freerunning cost election; unknown values are refused.
#![forbid(clippy::wildcard_enum_match_arm)]
use super::{WireError, WireErrorKind};
use vizier_magic::state::FreerunningCost;
pub(super) const fn encode(value: FreerunningCost) -> u32 {
    match value {
        FreerunningCost::Unpaid => 0,
        FreerunningCost::Paid => 1,
    }
}
pub(super) fn decode(value: u32) -> Result<FreerunningCost, WireError> {
    match value {
        0 => Ok(FreerunningCost::Unpaid),
        1 => Ok(FreerunningCost::Paid),
        _ => Err(WireError::new(
            WireErrorKind::UnknownTag,
            "stack_choices.freerunning",
        )),
    }
}

#[cfg(test)]
pub(super) mod tests {
    use super::*;
    pub(crate) fn election_roundtrips_and_refuses_unknown_tags() {
        for election in [FreerunningCost::Unpaid, FreerunningCost::Paid] {
            assert_eq!(decode(encode(election)).unwrap(), election);
            let choices = vizier_magic::state::StackChoices {
                freerunning: election,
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
        }
    }
}

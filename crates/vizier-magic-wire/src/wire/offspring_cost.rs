//! Stable wire values for offspring cost election; unknown values are refused.
#![forbid(clippy::wildcard_enum_match_arm)]
use super::{WireError, WireErrorKind};
use vizier_magic::state::OffspringCost;
pub(super) const fn encode(value: OffspringCost) -> u32 {
    match value {
        OffspringCost::Unpaid => 0,
        OffspringCost::Paid => 1,
    }
}
pub(super) fn decode(value: u32) -> Result<OffspringCost, WireError> {
    match value {
        0 => Ok(OffspringCost::Unpaid),
        1 => Ok(OffspringCost::Paid),
        _ => Err(WireError::new(
            WireErrorKind::UnknownTag,
            "stack_choices.offspring",
        )),
    }
}
#[cfg(test)]
pub(crate) mod tests {
    use super::*;
    pub(crate) fn election_roundtrip_and_unknown_tag_refusal() {
        for value in [OffspringCost::Unpaid, OffspringCost::Paid] {
            assert_eq!(decode(encode(value)).unwrap(), value);
            let choices = vizier_magic::state::StackChoices {
                offspring: value,
                ..Default::default()
            };
            let encoded = crate::wire::object::encode_choices(&choices);
            assert_eq!(
                crate::wire::object::decode_choices(encoded).unwrap(),
                choices
            );
        }
        let mut invalid =
            crate::wire::object::encode_choices(&vizier_magic::state::StackChoices::default());
        invalid.offspring = 2;
        assert!(crate::wire::object::decode_choices(invalid).is_err());
        assert!(decode(2).is_err());
        assert!(decode(u32::MAX).is_err());
    }
}

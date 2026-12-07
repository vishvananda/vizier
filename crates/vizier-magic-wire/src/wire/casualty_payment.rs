//! Stable wire values for casualty cost election; unknown values are refused.
#![forbid(clippy::wildcard_enum_match_arm)]
use super::{WireError, WireErrorKind};
use vizier_magic::state::CasualtyPayment;
pub(super) const fn encode(value: CasualtyPayment) -> u32 {
    match value {
        CasualtyPayment::Unpaid => 0,
        CasualtyPayment::Paid => 1,
    }
}
pub(super) fn decode(value: u32) -> Result<CasualtyPayment, WireError> {
    match value {
        0 => Ok(CasualtyPayment::Unpaid),
        1 => Ok(CasualtyPayment::Paid),
        _ => Err(WireError::new(
            WireErrorKind::UnknownTag,
            "stack_choices.casualty",
        )),
    }
}
#[cfg(test)]
pub(crate) mod tests {
    use super::*;
    pub(crate) fn election_roundtrip_and_unknown_tag_refusal() {
        for value in [CasualtyPayment::Unpaid, CasualtyPayment::Paid] {
            assert_eq!(decode(encode(value)).unwrap(), value);
            let choices = vizier_magic::state::StackChoices {
                casualty_paid: value,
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
        invalid.casualty_paid = 2;
        assert!(crate::wire::object::decode_choices(invalid).is_err());
        assert!(decode(2).is_err());
        assert!(decode(u32::MAX).is_err());
    }
}

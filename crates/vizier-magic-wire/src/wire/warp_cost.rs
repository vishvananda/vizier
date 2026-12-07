//! Stable wire values for warp cost election; unknown values are refused.
#![forbid(clippy::wildcard_enum_match_arm)]
use super::{WireError, WireErrorKind};
use vizier_magic::state::WarpCost;
pub(super) const fn encode(value: WarpCost) -> u32 {
    match value {
        WarpCost::Unpaid => 0,
        WarpCost::Paid => 1,
    }
}
pub(super) fn decode(value: u32) -> Result<WarpCost, WireError> {
    match value {
        0 => Ok(WarpCost::Unpaid),
        1 => Ok(WarpCost::Paid),
        _ => Err(WireError::new(
            WireErrorKind::UnknownTag,
            "stack_choices.warped",
        )),
    }
}
#[cfg(test)]
pub(crate) mod tests {
    use super::*;
    pub(crate) fn election_roundtrip_and_unknown_tag_refusal() {
        for value in [WarpCost::Unpaid, WarpCost::Paid] {
            assert_eq!(decode(encode(value)).unwrap(), value);
            let choices = vizier_magic::state::StackChoices {
                warped: value,
                blitzed: vizier_magic::state::BlitzCost::Unpaid,
                dashed: vizier_magic::state::DashCost::Unpaid,
                freerunning: vizier_magic::state::FreerunningCost::Unpaid,
                prowl: vizier_magic::state::ProwlCost::Unpaid,
                spectacle: vizier_magic::state::SpectacleCost::Unpaid,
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
        invalid.warped = 2;
        assert!(crate::wire::object::decode_choices(invalid).is_err());
        assert!(decode(2).is_err());
        assert!(decode(u32::MAX).is_err());
    }
}

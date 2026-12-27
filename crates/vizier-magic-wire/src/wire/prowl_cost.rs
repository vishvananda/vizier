//! Stable wire values for prowl cost election; unknown values are refused.
#![forbid(clippy::wildcard_enum_match_arm)]
use super::{WireError, WireErrorKind};
use vizier_magic::state::ProwlCost;
pub(super) const fn encode(value: ProwlCost) -> u32 {
    match value {
        ProwlCost::Unpaid => 0,
        ProwlCost::Paid => 1,
    }
}
pub(super) fn decode(value: u32) -> Result<ProwlCost, WireError> {
    match value {
        0 => Ok(ProwlCost::Unpaid),
        1 => Ok(ProwlCost::Paid),
        _ => Err(WireError::new(
            WireErrorKind::UnknownTag,
            "stack_choices.prowl",
        )),
    }
}

#[cfg(test)]
pub(super) mod tests {
    use super::*;
    pub(crate) fn election_roundtrips_and_refuses_unknown_tags() {
        for election in [ProwlCost::Unpaid, ProwlCost::Paid] {
            assert_eq!(decode(encode(election)).unwrap(), election);
            let mut choices = vizier_magic::state::StackChoices {
                prowl: election,
                ..Default::default()
            };
            choices.set_main_phase_caster(Some(vizier_core::PlayerId(1)));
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

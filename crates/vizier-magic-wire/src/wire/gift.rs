//! Additive encoding of the gift election; absence is not a declined promise.
use super::{WireError, WireErrorKind};
use vizier_magic::state::GiftPromise;
use vizier_protocol::vizier::mtg::v2 as wire;
pub(super) fn encode(value: GiftPromise) -> Option<wire::stack_choices::Gift> {
    use wire::stack_choices::Gift;
    match value {
        GiftPromise::Unannounced => None,
        GiftPromise::Declined => Some(Gift::GiftDeclined(true)),
        GiftPromise::Promised(player) => Some(Gift::GiftRecipient(super::encode_player(player))),
    }
}
pub(super) fn decode(value: Option<wire::stack_choices::Gift>) -> Result<GiftPromise, WireError> {
    use wire::stack_choices::Gift;
    match value {
        None => Ok(GiftPromise::Unannounced),
        Some(Gift::GiftDeclined(true)) => Ok(GiftPromise::Declined),
        Some(Gift::GiftRecipient(player)) => {
            Ok(GiftPromise::Promised(super::decode_player(player)))
        }
        Some(Gift::GiftDeclined(false)) => Err(WireError::new(
            WireErrorKind::InvalidDomain,
            "stack_choices.gift",
        )),
    }
}

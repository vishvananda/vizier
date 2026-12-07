use super::{
    BTreeSet, FrameError, FrameErrorKind, MAXIMUM_CARD_LIST_ITEMS, MAXIMUM_ITEMS,
    MAXIMUM_TEXT_BYTES, core, mtg,
};

pub(super) fn target_key(value: &mtg::ViewerTarget) -> Result<(u8, u64), FrameError> {
    match required(value.kind.as_ref(), "target.kind")? {
        mtg::viewer_target::Kind::Player(value) => Ok((0, u64::from(value.value))),
        mtg::viewer_target::Kind::Object(value) => Ok((1, value.value)),
        mtg::viewer_target::Kind::Team(value) => Ok((2, u64::from(value.value))),
    }
}

pub(super) fn unique_handles(
    values: &[core::ViewHandle],
    field: &'static str,
) -> Result<(), FrameError> {
    let mut seen = BTreeSet::new();
    for value in values {
        let handle = view_handle(Some(value), field)?;
        if !seen.insert(handle) {
            return invalid(FrameErrorKind::DuplicateKey, field);
        }
    }
    Ok(())
}

pub(super) fn view_handle(
    value: Option<&core::ViewHandle>,
    field: &'static str,
) -> Result<u64, FrameError> {
    positive_u64(required(value, field)?.value, field)
}

pub(super) fn known_handle(
    value: Option<&core::ViewHandle>,
    defined: &BTreeSet<u64>,
    field: &'static str,
) -> Result<(), FrameError> {
    let handle = view_handle(value, field)?;
    if defined.contains(&handle) {
        Ok(())
    } else {
        invalid(FrameErrorKind::UnknownHandle, field)
    }
}

pub(super) fn player(
    value: Option<&core::PlayerId>,
    field: &'static str,
) -> Result<u32, FrameError> {
    positive_u32(required(value, field)?.value, field)
}

pub(super) fn hash(value: Option<&core::Hash256>, field: &'static str) -> Result<(), FrameError> {
    if required(value, field)?.value.len() == 32 {
        Ok(())
    } else {
        invalid(FrameErrorKind::InvalidLength, field)
    }
}

pub(super) fn enum_value<E>(value: i32, field: &'static str) -> Result<E, FrameError>
where
    E: TryFrom<i32> + PartialEq + Default,
{
    let value =
        E::try_from(value).map_err(|_| FrameError::new(FrameErrorKind::UnknownEnum, field))?;
    if value == E::default() {
        invalid(FrameErrorKind::UnknownEnum, field)
    } else {
        Ok(value)
    }
}

pub(super) fn positive_u64(value: u64, field: &'static str) -> Result<u64, FrameError> {
    if value == 0 {
        invalid(FrameErrorKind::InvalidId, field)
    } else {
        Ok(value)
    }
}

pub(super) fn positive_u32(value: u32, field: &'static str) -> Result<u32, FrameError> {
    if value == 0 {
        invalid(FrameErrorKind::InvalidId, field)
    } else {
        Ok(value)
    }
}

pub(super) fn bounded(len: usize, field: &'static str) -> Result<(), FrameError> {
    if len > MAXIMUM_ITEMS {
        invalid(FrameErrorKind::CollectionTooLarge, field)
    } else {
        Ok(())
    }
}

pub(super) fn bounded_card_list(len: usize, field: &'static str) -> Result<(), FrameError> {
    if len > MAXIMUM_CARD_LIST_ITEMS {
        invalid(FrameErrorKind::CollectionTooLarge, field)
    } else {
        Ok(())
    }
}

pub(super) fn text(value: &str, field: &'static str) -> Result<(), FrameError> {
    if value.is_empty() || value.len() > MAXIMUM_TEXT_BYTES {
        invalid(FrameErrorKind::InvalidText, field)
    } else {
        Ok(())
    }
}

pub(super) fn optional_text(value: &str, field: &'static str) -> Result<(), FrameError> {
    if value.len() > MAXIMUM_TEXT_BYTES {
        invalid(FrameErrorKind::InvalidText, field)
    } else {
        Ok(())
    }
}

pub(super) fn required<'a, T>(
    value: Option<&'a T>,
    field: &'static str,
) -> Result<&'a T, FrameError> {
    value.ok_or_else(|| FrameError::new(FrameErrorKind::MissingField, field))
}

pub(super) fn invalid<T>(kind: FrameErrorKind, field: &'static str) -> Result<T, FrameError> {
    Err(FrameError::new(kind, field))
}

/// The floating mana a payment request offers, one offer a mana: each
/// offer id unique among every offer of the request.
pub(crate) fn validate_floating_offers(
    floating_offers: &[mtg::FloatingManaOffer],
    offers: &mut std::collections::BTreeSet<u64>,
) -> Result<(), FrameError> {
    bounded(floating_offers.len(), "payment.floating")?;
    for floating in floating_offers {
        let id = positive_u64(
            required(floating.offer_id.as_ref(), "payment.floating.offer_id")?.value,
            "payment.floating.offer_id",
        )?;
        if !offers.insert(id) {
            return invalid(FrameErrorKind::DuplicateKey, "payment.floating.offer_id");
        }
        enum_value::<mtg::ManaKind>(floating.mana_kind, "payment.floating.mana_kind")?;
        optional_text(&floating.restriction, "payment.floating.restriction")?;
        let source = floating.source.as_ref().map(Some);
        source.map_or(Ok(0), |handle| {
            view_handle(handle, "payment.floating.source")
        })?;
    }
    Ok(())
}

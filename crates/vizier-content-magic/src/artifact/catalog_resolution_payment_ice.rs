use super::{ArtifactError, Decoder};

pub(super) const fn move_selected_tag(keywords: bool, counter_scaled: bool, subtypes: bool) -> u8 {
    match (keywords, counter_scaled, subtypes) {
        (false, false, false) => 9,
        (true, false, false) => 12,
        (false, true, false) => 13,
        (true, true, false) => 14,
        (_, false, true) => 18,
        (_, true, true) => 19,
    }
}

pub(super) fn encode_counter(encoder: &mut super::Encoder, counter: Option<crate::CounterKind>) {
    if let Some(counter) = counter {
        encoder.u8(super::super::counter_kind_tag(counter));
    }
}

pub(super) fn decode_counter_scaled_move_selected(
    decoder: &mut Decoder<'_>,
    keywords: bool,
    subtypes: bool,
) -> Result<crate::ResolutionPaymentCost, ArtifactError> {
    Ok(crate::ResolutionPaymentCost::MoveSelectedPermanents {
        destination: super::decode_ability_zone(decoder.u8()?)?,
        selection: super::decode_resolution_selection(decoder, keywords, subtypes)?,
        quantity_variable: decoder.u16()?,
        minimum: decoder.u16()?,
        maximum: decoder.u16()?,
        mandatory: false,
        exact_source_counter: Some(super::super::decode_counter_kind(decoder.u8()?)?),
    })
}

#[cfg(test)]
mod tests {
    use super::move_selected_tag;

    #[test]
    fn move_selected_extensions_have_distinct_tags() {
        let mut tags = vec![
            move_selected_tag(false, false, false),
            move_selected_tag(true, false, false),
            move_selected_tag(false, true, false),
            move_selected_tag(true, true, false),
            move_selected_tag(false, false, true),
            move_selected_tag(false, true, true),
        ];
        tags.sort_unstable();
        tags.dedup();
        assert_eq!(tags.len(), 6);
    }
}

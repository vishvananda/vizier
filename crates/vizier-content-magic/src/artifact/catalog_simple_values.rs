pub(super) fn encode_type_line(
    encoder: &mut Encoder,
    value: &TypeLine,
) -> Result<(), ArtifactError> {
    encode_ids(encoder, &value.supertypes)?;
    encode_ids(encoder, &value.card_types)?;
    encode_ids(encoder, &value.subtypes)
}

pub(super) fn decode_type_line(decoder: &mut Decoder<'_>) -> Result<TypeLine, ArtifactError> {
    Ok(TypeLine {
        supertypes: decode_ids(decoder)?.into(),
        card_types: decode_ids(decoder)?.into(),
        subtypes: decode_ids(decoder)?.into(),
    })
}

pub(super) fn encode_option_number(
    encoder: &mut Encoder,
    value: Option<&NumberExpr>,
) -> Result<(), ArtifactError> {
    encoder.option(value, |encoder, value| encode_number(encoder, value, 0))
}

pub(super) fn decode_option_number(
    decoder: &mut Decoder<'_>,
) -> Result<Option<NumberExpr>, ArtifactError> {
    decoder.option(|decoder| decode_number(decoder, 0))
}

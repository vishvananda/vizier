pub(super) fn encode_option_id<K>(
    encoder: &mut Encoder,
    value: Option<DenseId<K>>,
) -> Result<(), ArtifactError> {
    encoder.reserve(0)?;
    encoder.bool(value.is_some());
    if let Some(value) = value {
        encode_id(encoder, value);
    }
    Ok(())
}

pub(super) fn decode_option_id<K>(
    decoder: &mut Decoder<'_>,
) -> Result<Option<DenseId<K>>, ArtifactError> {
    decoder.option(decode_id)
}


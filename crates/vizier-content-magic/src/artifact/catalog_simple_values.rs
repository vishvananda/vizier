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
    if value.is_some_and(contains_commander_color_cost_query) {
        return Err(ArtifactError::InvalidReference);
    }
    encoder.option(value, |encoder, value| encode_number(encoder, value, 0))
}

pub(super) fn decode_option_number(
    decoder: &mut Decoder<'_>,
) -> Result<Option<NumberExpr>, ArtifactError> {
    let value = decoder.option(|decoder| decode_number(decoder, 0))?;
    if value
        .as_ref()
        .is_some_and(contains_commander_color_cost_query)
    {
        return Err(ArtifactError::InvalidReference);
    }
    Ok(value)
}

// Optional catalog numbers describe printed or token characteristics, not costs.
fn contains_commander_color_cost_query(value: &NumberExpr) -> bool {
    let mut pending = vec![value];
    while let Some(value) = pending.pop() {
        match value {
            NumberExpr::Extension(crate::NumberQuery::ControllerCommanderColorCount) => {
                return true;
            }
            NumberExpr::Add(left, right) | NumberExpr::Subtract(left, right) => {
                pending.push(left);
                pending.push(right);
            }
            NumberExpr::Constant(_) | NumberExpr::Variable(_) | NumberExpr::Extension(_) => {}
        }
    }
    false
}

#[cfg(test)]
mod commander_color_characteristic_tests {
    use super::*;

    #[test]
    fn characteristic_codec_refuses_commander_color_count() {
        let query = NumberExpr::Extension(crate::NumberQuery::ControllerCommanderColorCount);
        let nested = NumberExpr::Add(Box::new(NumberExpr::Constant(1)), Box::new(query));
        assert!(encode_option_number(&mut Encoder::default(), Some(&nested)).is_err());

        let mut encoder = Encoder::default();
        encoder
            .option(Some(&nested), |encoder, value| {
                encode_number(encoder, value, 0)
            })
            .unwrap();
        let bytes = encoder.finish();
        assert!(decode_option_number(&mut Decoder::new(&bytes).unwrap()).is_err());
        assert!(
            encode_option_number(&mut Encoder::default(), Some(&NumberExpr::Constant(1))).is_ok()
        );
    }
}

//! Stable numeric-expression catalog tags.
use super::super::MAX_NUMBER_DEPTH;
use super::super::NumberVariable;
use super::{ArtifactError, Decoder, Encoder, NumberExpr, unknown};

pub(in crate::artifact::catalog) fn encode_number(
    encoder: &mut Encoder,
    value: &NumberExpr,
    depth: usize,
) -> Result<(), ArtifactError> {
    if depth > MAX_NUMBER_DEPTH {
        return Err(ArtifactError::LimitExceeded);
    }
    match value {
        NumberExpr::Extension(crate::NumberQuery::SelectedManaSymbols { color, per_symbol }) => {
            encoder.u8(13);
            encoder.u8(color.runtime_bit());
            encoder.i64(*per_symbol);
        }
        NumberExpr::Extension(crate::NumberQuery::AdditionalCostObjectPower) => {
            encoder.u8(16);
        }
        NumberExpr::Extension(crate::NumberQuery::GrantingObjectCounterCount(counter)) => {
            encoder.u8(17);
            encoder.u8(super::super::counter_kind_tag(*counter));
        }
        NumberExpr::Extension(crate::NumberQuery::SourceCounterCount(counter)) => {
            encoder.u8(18);
            encoder.u8(super::super::counter_kind_tag(*counter));
        }
        NumberExpr::Constant(value) => {
            encoder.u8(1);
            encoder.i64(*value);
        }
        NumberExpr::Variable(variable) => {
            encoder.u8(2);
            encoder.u8(match variable {
                NumberVariable::Star => 1,
                NumberVariable::ChosenX => 2,
                NumberVariable::TargetManaValue => 3,
                NumberVariable::ControllerSpeed => 4,
            });
        }
        NumberExpr::Extension(crate::NumberQuery::ControllerOpponentsAttackedThisCombat) => {
            encoder.u8(11);
        }
        NumberExpr::Extension(crate::NumberQuery::ControllerAttackingCreatureCount) => {
            encoder.u8(7);
        }
        NumberExpr::Extension(crate::NumberQuery::ControlledCreaturesWithCounterCount(counter)) => {
            encoder.u8(5);
            encoder.i64(counter.runtime_tag());
        }
        NumberExpr::Extension(crate::NumberQuery::ControlledPermanentColorCount) => {
            encoder.u8(9);
        }
        NumberExpr::Extension(crate::NumberQuery::TimesKicked(multiplier)) => {
            encoder.u8(6);
            encoder.u16(*multiplier);
        }
        NumberExpr::Extension(crate::NumberQuery::ControlledColoredCreaturesCount(color)) => {
            encoder.u8(8);
            encoder.u8(color.runtime_bit());
        }
        NumberExpr::Extension(crate::NumberQuery::GraveyardCardTypeCount(kind)) => {
            encoder.u8(10);
            encoder.u8(kind.runtime_bit());
        }
        NumberExpr::Extension(crate::NumberQuery::ControlledBasicLandTypeCount) => {
            encoder.u8(12);
        }
        NumberExpr::Extension(crate::NumberQuery::ControlledCreatureCount) => encoder.u8(15),
        NumberExpr::Extension(crate::NumberQuery::ControllerHandCardCount) => encoder.u8(28),
        NumberExpr::Extension(crate::NumberQuery::ControllerCommanderColorCount) => encoder.u8(29),
        NumberExpr::Extension(crate::NumberQuery::ControllerNonhandSpellsCastThisTurn) => {
            encoder.u8(14);
        }
        NumberExpr::Add(left, right) => {
            encoder.u8(3);
            encode_number(encoder, left, depth + 1)?;
            encode_number(encoder, right, depth + 1)?;
        }
        NumberExpr::Subtract(left, right) => {
            encoder.u8(4);
            encode_number(encoder, left, depth + 1)?;
            encode_number(encoder, right, depth + 1)?;
        }
    }
    Ok(())
}
pub(in crate::artifact::catalog) fn decode_number(
    decoder: &mut Decoder<'_>,
    depth: usize,
) -> Result<NumberExpr, ArtifactError> {
    if depth > MAX_NUMBER_DEPTH {
        return Err(ArtifactError::LimitExceeded);
    }
    Ok(match decoder.u8()? {
        1 => NumberExpr::Constant(decoder.i64()?),
        2 => NumberExpr::Variable(match decoder.u8()? {
            1 => NumberVariable::Star,
            2 => NumberVariable::ChosenX,
            3 => NumberVariable::TargetManaValue,
            4 => NumberVariable::ControllerSpeed,
            tag => return Err(unknown("number_variable", tag)),
        }),
        3 => NumberExpr::Add(
            Box::new(decode_number(decoder, depth + 1)?),
            Box::new(decode_number(decoder, depth + 1)?),
        ),
        4 => NumberExpr::Subtract(
            Box::new(decode_number(decoder, depth + 1)?),
            Box::new(decode_number(decoder, depth + 1)?),
        ),
        11 => NumberExpr::Extension(crate::NumberQuery::ControllerOpponentsAttackedThisCombat),
        7 => NumberExpr::Extension(crate::NumberQuery::ControllerAttackingCreatureCount),
        5 => NumberExpr::Extension(crate::NumberQuery::ControlledCreaturesWithCounterCount(
            crate::CounterKind::from_runtime_tag(decoder.i64()?)
                .ok_or(ArtifactError::InvalidReference)?,
        )),
        6 => NumberExpr::Extension(crate::NumberQuery::TimesKicked(decoder.u16()?)),
        8 => NumberExpr::Extension(crate::NumberQuery::ControlledColoredCreaturesCount(
            crate::ManaColor::from_runtime_bit(decoder.u8()?)
                .ok_or(ArtifactError::InvalidReference)?,
        )),
        9 => NumberExpr::Extension(crate::NumberQuery::ControlledPermanentColorCount),
        10 => NumberExpr::Extension(crate::NumberQuery::GraveyardCardTypeCount(
            {
                let bit = decoder.u8()?;
                crate::PermanentType::ALL
                    .into_iter()
                    .find(|kind| kind.runtime_bit() == bit)
            }
            .ok_or(ArtifactError::InvalidReference)?,
        )),
        13 => NumberExpr::Extension(crate::NumberQuery::SelectedManaSymbols {
            color: crate::ManaColor::from_runtime_bit(decoder.u8()?)
                .ok_or(ArtifactError::InvalidReference)?,
            per_symbol: decoder.i64()?,
        }),
        16 => NumberExpr::Extension(crate::NumberQuery::AdditionalCostObjectPower),
        17 => NumberExpr::Extension(crate::NumberQuery::GrantingObjectCounterCount(
            super::super::decode_counter_kind(decoder.u8()?)?,
        )),
        18 => NumberExpr::Extension(crate::NumberQuery::SourceCounterCount(
            super::super::decode_counter_kind(decoder.u8()?)?,
        )),
        12 => NumberExpr::Extension(crate::NumberQuery::ControlledBasicLandTypeCount),
        14 => NumberExpr::Extension(crate::NumberQuery::ControllerNonhandSpellsCastThisTurn),
        15 => NumberExpr::Extension(crate::NumberQuery::ControlledCreatureCount),
        28 => NumberExpr::Extension(crate::NumberQuery::ControllerHandCardCount),
        29 => NumberExpr::Extension(crate::NumberQuery::ControllerCommanderColorCount),
        tag => return Err(unknown("number_expr", tag)),
    })
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;

    pub(crate) fn source_counter_counts_have_a_distinct_stable_tag() {
        let value = NumberExpr::Extension(crate::NumberQuery::SourceCounterCount(
            crate::CounterKind::Page,
        ));
        let mut encoder = Encoder::default();
        encode_number(&mut encoder, &value, 0).unwrap();
        let bytes = encoder.finish();
        assert_eq!(bytes, [18, 55]);
        let mut decoder = Decoder::new(&bytes).unwrap();
        assert_eq!(decode_number(&mut decoder, 0).unwrap(), value);
        decoder.finish().unwrap();
        for bytes in [&[18][..], &[18, 255][..], &[255][..]] {
            assert!(decode_number(&mut Decoder::new(bytes).unwrap(), 0).is_err());
        }
    }
}

#[cfg(test)]
mod commander_color_count_tests {
    use super::*;

    #[test]
    fn commander_color_count_tag_and_cost_context() {
        let value = NumberExpr::Extension(crate::NumberQuery::ControllerCommanderColorCount);
        let mut encoder = Encoder::default();
        encode_number(&mut encoder, &value, 0).unwrap();
        let bytes = encoder.finish();
        assert_eq!(bytes, [29]);
        let mut decoder = Decoder::new(&bytes).unwrap();
        assert_eq!(decode_number(&mut decoder, 0).unwrap(), value);
        decoder.finish().unwrap();
        for tag in [0, 30, 255] {
            assert!(decode_number(&mut Decoder::new(&[tag]).unwrap(), 0).is_err());
        }
        let previous = NumberExpr::Extension(crate::NumberQuery::ControllerHandCardCount);
        let mut encoder = Encoder::default();
        encode_number(&mut encoder, &previous, 0).unwrap();
        assert_eq!(encoder.finish(), [28]);
        assert!(crate::artifact::catalog::validation::valid_positive_cost_expression(&value));
        assert!(!crate::artifact::catalog::validation::valid_nonnegative_cost_expression(&value));
        assert!(!crate::artifact::catalog::validation::valid_mana_value_expression(&value));
    }
}

use super::{ArtifactError, Decoder, Encoder, counter_kind_tag, decode_counter_kind, unknown};
use crate::{ResolutionNumberChoiceDefinition, ResolutionNumberExpression};

pub(super) fn encode_choice(
    encoder: &mut Encoder,
    choice: Option<&ResolutionNumberChoiceDefinition>,
) -> Result<(), ArtifactError> {
    encoder.option(choice, |encoder, choice| {
        encoder.u16(choice.variable);
        encode_expression(encoder, &choice.minimum)?;
        encode_expression(encoder, &choice.maximum)
    })
}

pub(super) fn decode_choice(
    decoder: &mut Decoder<'_>,
) -> Result<Option<ResolutionNumberChoiceDefinition>, ArtifactError> {
    decoder.option(|decoder| {
        Ok(ResolutionNumberChoiceDefinition {
            variable: decoder.u16()?,
            minimum: decode_expression(decoder)?,
            maximum: decode_expression(decoder)?,
        })
    })
}

pub(super) fn encode_expression(
    encoder: &mut Encoder,
    expression: &ResolutionNumberExpression,
) -> Result<(), ArtifactError> {
    encode_nested(encoder, expression, 0)
}

fn encode_nested(
    encoder: &mut Encoder,
    expression: &ResolutionNumberExpression,
    depth: u8,
) -> Result<(), ArtifactError> {
    if depth >= 8 {
        return Err(ArtifactError::LimitExceeded);
    }
    match expression {
        ResolutionNumberExpression::ControllerDevotion { color } => {
            encoder.u8(11);
            encoder.u8(color.runtime_bit());
        }
        ResolutionNumberExpression::OpponentsDamageThisTurn => encoder.u8(9),
        ResolutionNumberExpression::AnnouncedSpellX => encoder.u8(12),
        ResolutionNumberExpression::Constant(value) => {
            encoder.u8(1);
            encoder.i64(*value);
        }
        ResolutionNumberExpression::EmergeSacrificeToughness {
            object_index,
            otherwise,
        } => {
            encoder.u8(8);
            encoder.u16(*object_index);
            encoder.i64(*otherwise);
        }
        ResolutionNumberExpression::ObjectManaValue { object_index } => {
            encoder.u8(2);
            encoder.u16(*object_index);
        }
        ResolutionNumberExpression::SubtractFloorZero {
            minuend,
            subtrahend,
        } => {
            encoder.u8(3);
            encode_nested(encoder, minuend, depth + 1)?;
            encode_nested(encoder, subtrahend, depth + 1)?;
        }
        ResolutionNumberExpression::ActivationVariable { variable } => {
            encoder.u8(4);
            encoder.u16(*variable);
        }
        ResolutionNumberExpression::ResolutionVariable { variable } => {
            encoder.u8(6);
            encoder.u16(*variable);
        }
        ResolutionNumberExpression::SourceCharacteristicCount { count } => {
            encoder.u8(7);
            encoder
                .u8(u8::try_from(count.runtime_tag()).map_err(|_| ArtifactError::LimitExceeded)?);
        }
        ResolutionNumberExpression::SourcePower => encoder.u8(10),
        ResolutionNumberExpression::SourceCounterCount { counter } => {
            encoder.u8(5);
            encoder.u8(counter_kind_tag(*counter));
        }
    }
    Ok(())
}

pub(super) fn decode_expression(
    decoder: &mut Decoder<'_>,
) -> Result<ResolutionNumberExpression, ArtifactError> {
    decode_nested(decoder, 0)
}

fn decode_nested(
    decoder: &mut Decoder<'_>,
    depth: u8,
) -> Result<ResolutionNumberExpression, ArtifactError> {
    if depth >= 8 {
        return Err(ArtifactError::LimitExceeded);
    }
    match decoder.u8()? {
        11 => {
            let color = decoder.u8()?;
            Ok(ResolutionNumberExpression::ControllerDevotion {
                color: crate::ManaColor::from_runtime_bit(color)
                    .ok_or_else(|| unknown("devotion color", color))?,
            })
        }
        9 => Ok(ResolutionNumberExpression::OpponentsDamageThisTurn),
        12 => Ok(ResolutionNumberExpression::AnnouncedSpellX),
        1 => Ok(ResolutionNumberExpression::Constant(decoder.i64()?)),
        8 => Ok(ResolutionNumberExpression::EmergeSacrificeToughness {
            object_index: decoder.u16()?,
            otherwise: decoder.i64()?,
        }),
        2 => Ok(ResolutionNumberExpression::ObjectManaValue {
            object_index: decoder.u16()?,
        }),
        3 => Ok(ResolutionNumberExpression::SubtractFloorZero {
            minuend: Box::new(decode_nested(decoder, depth + 1)?),
            subtrahend: Box::new(decode_nested(decoder, depth + 1)?),
        }),
        4 => Ok(ResolutionNumberExpression::ActivationVariable {
            variable: decoder.u16()?,
        }),
        6 => Ok(ResolutionNumberExpression::ResolutionVariable {
            variable: decoder.u16()?,
        }),
        10 => Ok(ResolutionNumberExpression::SourcePower),
        5 => Ok(ResolutionNumberExpression::SourceCounterCount {
            counter: decode_counter_kind(decoder.u8()?)?,
        }),
        7 => {
            let tag = decoder.u8()?;
            Ok(ResolutionNumberExpression::SourceCharacteristicCount {
                count: crate::CharacteristicCount::from_runtime_tag(i64::from(tag))
                    .ok_or_else(|| unknown("characteristic count", tag))?,
            })
        }
        tag => Err(unknown("resolution number expression", tag)),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn resolution_number_choice_codec_preserves_tags_and_rejects_bad_bounds_encoding() {
        let expressions = [
            (ResolutionNumberExpression::SourcePower, vec![10]),
            (
                ResolutionNumberExpression::SourceCharacteristicCount {
                    count: crate::CharacteristicCount::SourceControllerArtifacts,
                },
                vec![7, 16],
            ),
            (
                ResolutionNumberExpression::SourceCharacteristicCount {
                    count: crate::CharacteristicCount::OwnBushidoValue,
                },
                vec![7, 63],
            ),
            (
                ResolutionNumberExpression::Constant(7),
                vec![1, 7, 0, 0, 0, 0, 0, 0, 0],
            ),
            (
                ResolutionNumberExpression::ObjectManaValue { object_index: 2 },
                vec![2, 2, 0],
            ),
            (
                ResolutionNumberExpression::ActivationVariable { variable: 19 },
                vec![4, 19, 0],
            ),
            (
                ResolutionNumberExpression::SourceCounterCount {
                    counter: crate::CounterKind::PlusOnePlusOne,
                },
                vec![5, 1],
            ),
        ];
        for (expression, expected) in expressions {
            let mut encoder = Encoder::default();
            encode_expression(&mut encoder, &expression).expect("expression");
            let bytes = encoder.finish();
            assert_eq!(bytes, expected);
            for length in 0..bytes.len() {
                assert!(
                    decode_expression(&mut Decoder::new(&bytes[..length]).expect("decoder"))
                        .is_err()
                );
            }
            assert_eq!(
                decode_expression(&mut Decoder::new(&bytes).expect("decoder")).expect("round trip"),
                expression
            );
            let choice = ResolutionNumberChoiceDefinition {
                variable: 29,
                minimum: ResolutionNumberExpression::Constant(0),
                maximum: expression,
            };
            let mut encoder = Encoder::default();
            encode_choice(&mut encoder, Some(&choice)).expect("choice");
            let bytes = encoder.finish();
            assert_eq!(
                decode_choice(&mut Decoder::new(&bytes).expect("decoder"))
                    .expect("choice round trip"),
                Some(choice)
            );
        }
        for bytes in [&[6][..], &[5, 255], &[4, 0], &[7, 62], &[7, 71], &[7, 255]] {
            assert!(decode_expression(&mut Decoder::new(bytes).expect("decoder")).is_err());
        }
    }

    #[test]
    fn resolution_number_expression_codec_bounds_recursive_work() {
        let mut expression = ResolutionNumberExpression::Constant(1);
        for _ in 0..7 {
            expression = ResolutionNumberExpression::SubtractFloorZero {
                minuend: Box::new(expression),
                subtrahend: Box::new(ResolutionNumberExpression::Constant(0)),
            };
        }
        let mut encoder = Encoder::default();
        encode_expression(&mut encoder, &expression).expect("maximum nesting");
        let bytes = encoder.finish();
        assert_eq!(
            decode_expression(&mut Decoder::new(&bytes).expect("decoder"))
                .expect("nested expression"),
            expression
        );
        let too_deep = ResolutionNumberExpression::SubtractFloorZero {
            minuend: Box::new(expression),
            subtrahend: Box::new(ResolutionNumberExpression::Constant(0)),
        };
        assert!(matches!(
            encode_expression(&mut Encoder::default(), &too_deep),
            Err(ArtifactError::LimitExceeded)
        ));
        let malformed = vec![3; 9];
        assert!(matches!(
            decode_expression(&mut Decoder::new(&malformed).expect("decoder")),
            Err(ArtifactError::LimitExceeded)
        ));
    }
}

#[cfg(test)]
#[test]
fn announced_spell_x_round_trips_and_rejects_next_unknown_tag() {
    let mut encoder = Encoder::default();
    encode_expression(&mut encoder, &ResolutionNumberExpression::AnnouncedSpellX).unwrap();
    let bytes = encoder.finish();
    assert_eq!(bytes, [12]);
    let mut decoder = Decoder::new(&bytes).unwrap();
    assert_eq!(
        decode_expression(&mut decoder).unwrap(),
        ResolutionNumberExpression::AnnouncedSpellX
    );
    decoder.finish().unwrap();
    assert!(decode_expression(&mut Decoder::new(&[13]).unwrap()).is_err());
}

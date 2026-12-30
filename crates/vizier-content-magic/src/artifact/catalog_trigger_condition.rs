//! Stable tags for typed intervening-if conditions.
use super::{
    ArtifactError, Decoder, Encoder, decode_id, decode_ids, encode_id, encode_ids, unknown,
};
use crate::TriggerConditionDefinition;

#[test]
fn web_slinging_and_prowl_keep_distinct_condition_tags() {
    variable_casualty_keeps_the_numeric_condition_encoding();
    let mut bytes = Vec::new();
    for (condition, tag) in [
        (TriggerConditionDefinition::SourceProwlPaid, 22),
        (TriggerConditionDefinition::SourceWasWebSlung, 23),
    ] {
        let mut encoder = Encoder::default();
        encode(&mut encoder, &condition).unwrap();
        let payload = encoder.finish();
        assert_eq!(payload, [tag]);
        let mut decoder = Decoder::new(&payload).unwrap();
        assert_eq!(decode(&mut decoder).unwrap(), condition);
        decoder.finish().unwrap();
        bytes.push(payload);
    }
    assert_ne!(bytes[0], bytes[1]);
    assert!(decode(&mut Decoder::new(&[255]).unwrap()).is_err());
    let condition = TriggerConditionDefinition::AttachedObjectIsTapped;
    let mut encoder = Encoder::default();
    encode(&mut encoder, &condition).unwrap();
    let payload = encoder.finish();
    assert_eq!(payload, [25]);
    let mut decoder = Decoder::new(&payload).unwrap();
    assert_eq!(decode(&mut decoder).unwrap(), condition);
    decoder.finish().unwrap();
}
pub(super) fn encode(
    encoder: &mut Encoder,
    condition: &TriggerConditionDefinition,
) -> Result<(), ArtifactError> {
    match condition {
        TriggerConditionDefinition::Program(program) => {
            encoder.u8(28);
            encode_id(encoder, *program);
            Ok(())
        }
        TriggerConditionDefinition::CastFact(test) => {
            if !test.fact.supports_trigger_condition() {
                return Err(ArtifactError::InvalidReference);
            }
            encoder.u8(26);
            encoder.u16(test.code());
            Ok(())
        }
        TriggerConditionDefinition::SourceCasualtyVariablePaid => {
            encoder.u8(24);
            Ok(())
        }
        TriggerConditionDefinition::SourceCasualtyPaid(power) => {
            encoder.u8(17);
            encoder.u16(*power);
            Ok(())
        }
        TriggerConditionDefinition::SourceNotSolved => {
            encoder.u8(18);
            Ok(())
        }
        TriggerConditionDefinition::SourceTributeNotPaid => {
            encoder.u8(21);
            Ok(())
        }
        TriggerConditionDefinition::SourceNotRenowned => {
            encoder.u8(15);
            Ok(())
        }
        TriggerConditionDefinition::SourceOffspringPaid(cost) => {
            encoder.u8(14);
            encoder.len(cost.symbols.len())?;
            for symbol in &cost.symbols {
                super::encode_mana_symbol(encoder, symbol)?;
            }
            Ok(())
        }
        TriggerConditionDefinition::SoulbondAvailable => {
            encoder.u8(13);
            Ok(())
        }
        crate::TriggerConditionDefinition::NoSpellsCastLastTurn => {
            encoder.u8(7);
            Ok(())
        }
        crate::TriggerConditionDefinition::PlayerCastTwoOrMoreSpellsLastTurn => {
            encoder.u8(8);
            Ok(())
        }
        crate::TriggerConditionDefinition::SourceWasCast => {
            encoder.u8(9);
            Ok(())
        }
        crate::TriggerConditionDefinition::SourceWasWebSlung => {
            encoder.u8(23);
            Ok(())
        }
        crate::TriggerConditionDefinition::SourceImpending => {
            encoder.u8(27);
            Ok(())
        }
        crate::TriggerConditionDefinition::SourceWasEvoked => {
            encoder.u8(6);
            Ok(())
        }
        crate::TriggerConditionDefinition::SourceSpectaclePaid => {
            encoder.u8(20);
            Ok(())
        }
        crate::TriggerConditionDefinition::SourceProwlPaid => {
            encoder.u8(22);
            Ok(())
        }
        crate::TriggerConditionDefinition::SourceGiftPromised => {
            encoder.u8(10);
            Ok(())
        }
        crate::TriggerConditionDefinition::SourceHasNoCounter { counter } => {
            encoder.u8(12);
            encoder.u8(counter.tag());
            Ok(())
        }
        crate::TriggerConditionDefinition::SourceWasBargained => {
            encoder.u8(11);
            Ok(())
        }
        crate::TriggerConditionDefinition::SourceManaSpentAtLeast { color, minimum } => {
            encoder.u8(16);
            encoder.u8(color.map_or(0, crate::ManaColor::runtime_bit));
            encoder.u32(*minimum);
            Ok(())
        }
        TriggerConditionDefinition::SourceChosenXAtLeast { minimum } => {
            encoder.u8(19);
            encoder.u32(*minimum);
            Ok(())
        }
        crate::TriggerConditionDefinition::SourceWasKicked => {
            encoder.u8(4);
            Ok(())
        }
        crate::TriggerConditionDefinition::SourceControlledSincePreviousUpkeep => {
            encoder.u8(5);
            Ok(())
        }
        crate::TriggerConditionDefinition::NoPermanents { card_types } => {
            encoder.u8(1);
            encode_ids(encoder, card_types)
        }
        crate::TriggerConditionDefinition::AttachedObjectHasKeyword { keyword } => {
            encoder.u8(2);
            encode_id(encoder, *keyword);
            Ok(())
        }
        crate::TriggerConditionDefinition::AttachedObjectIsTapped => {
            encoder.u8(25);
            Ok(())
        }
        crate::TriggerConditionDefinition::SourceAttackedOrBlockedThisCombat => {
            encoder.u8(3);
            Ok(())
        }
    }
}
pub(super) fn decode(
    decoder: &mut Decoder<'_>,
) -> Result<TriggerConditionDefinition, ArtifactError> {
    match decoder.u8()? {
        24 => Ok(TriggerConditionDefinition::SourceCasualtyVariablePaid),
        17 => Ok(TriggerConditionDefinition::SourceCasualtyPaid(
            decoder.u16()?,
        )),
        21 => Ok(TriggerConditionDefinition::SourceTributeNotPaid),
        15 => Ok(TriggerConditionDefinition::SourceNotRenowned),
        18 => Ok(TriggerConditionDefinition::SourceNotSolved),
        14 => Ok(TriggerConditionDefinition::SourceOffspringPaid(
            crate::ManaCostExpr {
                symbols: decoder.vec(super::decode_mana_symbol)?,
            },
        )),
        13 => Ok(TriggerConditionDefinition::SoulbondAvailable),
        7 => Ok(crate::TriggerConditionDefinition::NoSpellsCastLastTurn),
        8 => Ok(crate::TriggerConditionDefinition::PlayerCastTwoOrMoreSpellsLastTurn),
        9 => Ok(crate::TriggerConditionDefinition::SourceWasCast),
        6 => Ok(crate::TriggerConditionDefinition::SourceWasEvoked),
        23 => Ok(crate::TriggerConditionDefinition::SourceWasWebSlung),
        20 => Ok(crate::TriggerConditionDefinition::SourceSpectaclePaid),
        22 => Ok(crate::TriggerConditionDefinition::SourceProwlPaid),
        10 => Ok(crate::TriggerConditionDefinition::SourceGiftPromised),
        11 => Ok(crate::TriggerConditionDefinition::SourceWasBargained),
        12 => {
            let tag = decoder.u8()?;
            let counter = crate::CounterKind::from_runtime_tag(i64::from(tag))
                .ok_or_else(|| unknown("trigger source counter", tag))?;
            Ok(crate::TriggerConditionDefinition::SourceHasNoCounter { counter })
        }
        16 => {
            let tag = decoder.u8()?;
            let color = if tag == 0 {
                None
            } else {
                Some(
                    crate::ManaColor::from_runtime_bit(tag)
                        .ok_or_else(|| unknown("spent mana color", tag))?,
                )
            };
            Ok(crate::TriggerConditionDefinition::SourceManaSpentAtLeast {
                color,
                minimum: decoder.u32()?,
            })
        }
        19 => Ok(TriggerConditionDefinition::SourceChosenXAtLeast {
            minimum: decoder.u32()?,
        }),
        4 => Ok(crate::TriggerConditionDefinition::SourceWasKicked),
        5 => Ok(crate::TriggerConditionDefinition::SourceControlledSincePreviousUpkeep),
        1 => Ok(crate::TriggerConditionDefinition::NoPermanents {
            card_types: decode_ids(decoder)?,
        }),
        2 => Ok(
            crate::TriggerConditionDefinition::AttachedObjectHasKeyword {
                keyword: decode_id(decoder)?,
            },
        ),
        3 => Ok(crate::TriggerConditionDefinition::SourceAttackedOrBlockedThisCombat),
        25 => Ok(crate::TriggerConditionDefinition::AttachedObjectIsTapped),
        27 => Ok(crate::TriggerConditionDefinition::SourceImpending),
        26 => {
            let code = decoder.u16()?;
            crate::CastTest::from_code(code)
                .filter(|test| test.fact.supports_trigger_condition())
                .map(TriggerConditionDefinition::CastFact)
                .ok_or(ArtifactError::InvalidReference)
        }
        28 => Ok(TriggerConditionDefinition::Program(decode_id(decoder)?)),
        tag => Err(unknown("trigger intervening condition", tag)),
    }
}

#[cfg(test)]
fn variable_casualty_keeps_the_numeric_condition_encoding() {
    for (condition, expected) in [
        (
            TriggerConditionDefinition::SourceCasualtyPaid(7),
            vec![17, 7, 0],
        ),
        (
            TriggerConditionDefinition::SourceCasualtyVariablePaid,
            vec![24],
        ),
    ] {
        let mut encoder = Encoder::default();
        encode(&mut encoder, &condition).unwrap();
        let bytes = encoder.finish();
        assert_eq!(bytes, expected);
        let mut decoder = Decoder::new(&bytes).unwrap();
        assert_eq!(decode(&mut decoder).unwrap(), condition);
        decoder.finish().unwrap();
    }
    assert!(decode(&mut Decoder::new(&[255]).unwrap()).is_err());
}

#[cfg(test)]
mod tests {
    use super::*;

    fn casting_x_threshold_roundtrips_and_refuses_unknown_tags() {
        for minimum in [0, 4, 5, 6, u32::MAX] {
            let condition = TriggerConditionDefinition::SourceChosenXAtLeast { minimum };
            let mut encoder = Encoder::default();
            encode(&mut encoder, &condition).unwrap();
            let bytes = encoder.finish();
            assert_eq!(bytes[0], 19);
            let mut decoder = Decoder::new(&bytes).unwrap();
            assert_eq!(decode(&mut decoder).unwrap(), condition);
            decoder.finish().unwrap();
        }
        let mut decoder = Decoder::new(&[255]).unwrap();
        assert!(decode(&mut decoder).is_err());
    }

    #[test]
    fn adamant_uses_a_distinct_tag_and_roundtrips_color_thresholds() {
        casting_x_threshold_roundtrips_and_refuses_unknown_tags();
        for color in [
            None,
            Some(crate::ManaColor::White),
            Some(crate::ManaColor::Blue),
            Some(crate::ManaColor::Black),
            Some(crate::ManaColor::Red),
            Some(crate::ManaColor::Green),
        ] {
            let condition =
                TriggerConditionDefinition::SourceManaSpentAtLeast { color, minimum: 3 };
            let mut encoder = Encoder::default();
            encode(&mut encoder, &condition).unwrap();
            let bytes = encoder.finish();
            assert_eq!(bytes[0], 16);
            let mut decoder = Decoder::new(&bytes).unwrap();
            assert_eq!(decode(&mut decoder).unwrap(), condition);
            decoder.finish().unwrap();
        }
        // Unknown color tags must not be admitted as a supported predicate.
        let mut decoder = Decoder::new(&[16, 255, 3, 0, 0, 0]).unwrap();
        assert!(decode(&mut decoder).is_err());
    }

    #[test]
    fn soulbond_preserves_bargain_and_source_counter_tags() {
        for (condition, tag) in [
            (TriggerConditionDefinition::SourceWasBargained, 11),
            (TriggerConditionDefinition::SourceSpectaclePaid, 20),
            (TriggerConditionDefinition::SourceTributeNotPaid, 21),
            (
                TriggerConditionDefinition::SourceHasNoCounter {
                    counter: crate::CounterKind::PlusOnePlusOne,
                },
                12,
            ),
            (TriggerConditionDefinition::SoulbondAvailable, 13),
            (TriggerConditionDefinition::SourceNotRenowned, 15),
            (
                TriggerConditionDefinition::SourceOffspringPaid(crate::ManaCostExpr {
                    symbols: vec![crate::ManaSymbol::Generic(2)],
                }),
                14,
            ),
        ] {
            let mut encoder = Encoder::default();
            encode(&mut encoder, &condition).unwrap();
            let bytes = encoder.finish();
            assert_eq!(bytes[0], tag);
            let mut decoder = Decoder::new(&bytes).unwrap();
            assert_eq!(decode(&mut decoder).unwrap(), condition);
            decoder.finish().unwrap();
        }
        let mut decoder = Decoder::new(&[255]).unwrap();
        assert!(decode(&mut decoder).is_err());
    }

    #[test]
    fn prowl_and_tribute_conditions_keep_distinct_tags() {
        for (condition, tag) in [
            (TriggerConditionDefinition::SourceTributeNotPaid, 21),
            (TriggerConditionDefinition::SourceProwlPaid, 22),
        ] {
            let mut encoder = Encoder::default();
            encode(&mut encoder, &condition).expect("encode condition");
            let bytes = encoder.finish();
            assert_eq!(bytes, vec![tag]);
            assert_eq!(
                decode(&mut Decoder::new(&bytes).unwrap()).unwrap(),
                condition
            );
        }
        assert!(decode(&mut Decoder::new(&[u8::MAX]).unwrap()).is_err());
    }
}

#[cfg(test)]
#[test]
fn cast_fact_trigger_codec_refuses_query_only_and_unknown_operands() {
    for code in 0..72 {
        let test = crate::CastTest::from_code(code).unwrap();
        let condition = TriggerConditionDefinition::CastFact(test);
        let mut encoder = Encoder::default();
        encode(&mut encoder, &condition).unwrap();
        let bytes = encoder.finish();
        let mut decoder = Decoder::new(&bytes).unwrap();
        assert_eq!(decode(&mut decoder).unwrap(), condition);
        decoder.finish().unwrap();
    }
    for code in [72_u16, 73, 74, u16::MAX] {
        if let Some(test) = crate::CastTest::from_code(code) {
            let mut encoder = Encoder::default();
            assert!(encode(&mut encoder, &TriggerConditionDefinition::CastFact(test)).is_err());
        }
        let [low, high] = code.to_le_bytes();
        let bytes = [26, low, high];
        let mut decoder = Decoder::new(&bytes).unwrap();
        assert!(decode(&mut decoder).is_err());
    }
}

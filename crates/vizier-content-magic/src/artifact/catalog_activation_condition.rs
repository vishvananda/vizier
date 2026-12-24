use vizier_rules::IntegerComparison;

use super::{ArtifactError, Decoder, Encoder, counter_kind_tag, decode_counter_kind, unknown};

pub(super) fn encode(
    encoder: &mut Encoder,
    conditions: &[crate::ActivationCondition],
) -> Result<(), ArtifactError> {
    encoder.len(conditions.len())?;
    for condition in conditions {
        match condition.value {
            crate::ActivationConditionValue::ActivatorGraveyardSubtype(subtype) => {
                encoder.u8(12);
                super::values::encode_id(encoder, subtype);
            }
            crate::ActivationConditionValue::ActivatorControlsCreaturePowerAtLeast(threshold) => {
                encoder.u8(11);
                encoder.i64(threshold);
            }
            crate::ActivationConditionValue::AbilityConditionProgram => encoder.u8(25),
            crate::ActivationConditionValue::SourceClassLevel => encoder.u8(9),
            crate::ActivationConditionValue::ActivatorHandSize => encoder.u8(1),
            crate::ActivationConditionValue::CreatureCardsAboveSource => encoder.u8(2),
            crate::ActivationConditionValue::SourceIsBlocked => encoder.u8(4),
            crate::ActivationConditionValue::SourceAttackedThisTurn => encoder.u8(13),
            crate::ActivationConditionValue::SourceCounterCount(counter) => {
                encoder.u8(3);
                encoder.u8(counter_kind_tag(counter));
            }
            crate::ActivationConditionValue::ActivatorControlsSnowLand => encoder.u8(5),
            crate::ActivationConditionValue::ActivatorControlsSnowMountain => encoder.u8(6),
            crate::ActivationConditionValue::DefendingPlayerControlsSnowLand => encoder.u8(7),
            crate::ActivationConditionValue::ActivatorControlsCreatureWithFlying => encoder.u8(8),
            crate::ActivationConditionValue::ActivatorCreatureTotalPower => encoder.u8(14),
            crate::ActivationConditionValue::ActivatorDistinctCreaturePowerCount => encoder.u8(10),
            crate::ActivationConditionValue::AttachedObjectIsWhite => encoder.u8(15),
            crate::ActivationConditionValue::ActivatorObjectCount(count) => {
                encoder.u8(16);
                let [kind, operand] = count.encoding();
                encoder.u8(kind);
                encoder.u8(operand);
            }
            crate::ActivationConditionValue::ActivatorHasCitysBlessing => encoder.u8(17),
            crate::ActivationConditionValue::SourcePower => encoder.u8(18),
            crate::ActivationConditionValue::SourceIsAttacking => encoder.u8(19),
            crate::ActivationConditionValue::CreaturesDiedThisTurn => encoder.u8(20),
            crate::ActivationConditionValue::ActivatorAttackedThisTurn => encoder.u8(21),
            crate::ActivationConditionValue::ActivatorGraveyardCardTypes => encoder.u8(22),
            crate::ActivationConditionValue::MaximumOpponentPoison => encoder.u8(23),
            crate::ActivationConditionValue::ActivatorSpellsCastThisTurn(qualifier) => {
                encoder.u8(24);
                encoder.u8(qualifier.map_or(0, crate::SpellCastQualifier::tag));
            }
        }
        encoder.u8(condition.comparison.tag());
        encoder.i64(condition.operand);
    }
    Ok(())
}

pub(super) fn decode(
    decoder: &mut Decoder<'_>,
) -> Result<Vec<crate::ActivationCondition>, ArtifactError> {
    decoder.vec(|decoder| {
        let value = match decoder.u8()? {
            14 => crate::ActivationConditionValue::ActivatorCreatureTotalPower,
            12 => crate::ActivationConditionValue::ActivatorGraveyardSubtype(
                super::values::decode_id(decoder)?,
            ),
            11 => crate::ActivationConditionValue::ActivatorControlsCreaturePowerAtLeast(
                decoder.i64()?,
            ),
            9 => crate::ActivationConditionValue::SourceClassLevel,
            1 => crate::ActivationConditionValue::ActivatorHandSize,
            2 => crate::ActivationConditionValue::CreatureCardsAboveSource,
            4 => crate::ActivationConditionValue::SourceIsBlocked,
            13 => crate::ActivationConditionValue::SourceAttackedThisTurn,
            3 => crate::ActivationConditionValue::SourceCounterCount(decode_counter_kind(
                decoder.u8()?,
            )?),
            5 => crate::ActivationConditionValue::ActivatorControlsSnowLand,
            6 => crate::ActivationConditionValue::ActivatorControlsSnowMountain,
            7 => crate::ActivationConditionValue::DefendingPlayerControlsSnowLand,
            8 => crate::ActivationConditionValue::ActivatorControlsCreatureWithFlying,
            10 => crate::ActivationConditionValue::ActivatorDistinctCreaturePowerCount,
            15 => crate::ActivationConditionValue::AttachedObjectIsWhite,
            16 => {
                let kind = decoder.u8()?;
                let operand = decoder.u8()?;
                crate::ActivationConditionValue::ActivatorObjectCount(
                    crate::ActivationObjectCount::from_encoding([kind, operand])
                        .ok_or_else(|| unknown("activation object count selector", operand))?,
                )
            }
            17 => crate::ActivationConditionValue::ActivatorHasCitysBlessing,
            18 => crate::ActivationConditionValue::SourcePower,
            19 => crate::ActivationConditionValue::SourceIsAttacking,
            20 => crate::ActivationConditionValue::CreaturesDiedThisTurn,
            21 => crate::ActivationConditionValue::ActivatorAttackedThisTurn,
            22 => crate::ActivationConditionValue::ActivatorGraveyardCardTypes,
            23 => crate::ActivationConditionValue::MaximumOpponentPoison,
            24 => crate::ActivationConditionValue::ActivatorSpellsCastThisTurn(
                match decoder.u8()? {
                    0 => None,
                    tag => Some(
                        crate::SpellCastQualifier::from_tag(tag)
                            .ok_or_else(|| unknown("activation spell qualifier", tag))?,
                    ),
                },
            ),
            25 => crate::ActivationConditionValue::AbilityConditionProgram,
            tag => return Err(unknown("activation condition value", tag)),
        };
        let comparison_tag = decoder.u8()?;
        let comparison = IntegerComparison::from_tag(comparison_tag)
            .ok_or_else(|| unknown("integer comparison", comparison_tag))?;
        Ok(crate::ActivationCondition {
            value,
            comparison,
            operand: decoder.i64()?,
        })
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{ActivationCondition, ActivationConditionValue};

    #[test]
    fn cast_history_distinguishes_all_spells_and_rejects_unknown_qualifiers() {
        use crate::SpellCastQualifier;
        for qualifier in std::iter::once(None).chain(SpellCastQualifier::ALL.map(Some)) {
            let condition = ActivationCondition {
                value: ActivationConditionValue::ActivatorSpellsCastThisTurn(qualifier),
                comparison: IntegerComparison::GreaterThanOrEqual,
                operand: 2,
            };
            let mut encoder = Encoder::default();
            encode(&mut encoder, &[condition]).unwrap();
            let mut bytes = encoder.finish();
            let mut decoder = Decoder::new(&bytes).unwrap();
            assert_eq!(decode(&mut decoder).unwrap(), vec![condition]);
            decoder.finish().unwrap();
            let offset = bytes.len() - 10;
            assert_eq!(bytes[offset], qualifier.map_or(0, SpellCastQualifier::tag));
            bytes[offset] = u8::MAX;
            assert!(decode(&mut Decoder::new(&bytes).unwrap()).is_err());
        }
    }

    #[test]
    fn citys_blessing_activation_condition_round_trips_and_unknown_tags_fail() {
        let condition = ActivationCondition {
            value: ActivationConditionValue::ActivatorHasCitysBlessing,
            comparison: IntegerComparison::GreaterThanOrEqual,
            operand: 1,
        };
        let mut encoder = Encoder::default();
        encode(&mut encoder, &[condition]).unwrap();
        let bytes = encoder.finish();
        let mut decoder = Decoder::new(&bytes).unwrap();
        assert_eq!(decode(&mut decoder).unwrap(), vec![condition]);
        decoder.finish().unwrap();
        let mut unknown_bytes = bytes;
        // The vector length precedes its first value tag.
        let offset = unknown_bytes.len() - 10;
        assert_eq!(unknown_bytes[offset], 17);
        unknown_bytes[offset] = 26;
        assert!(decode(&mut Decoder::new(&unknown_bytes).unwrap()).is_err());
    }
}

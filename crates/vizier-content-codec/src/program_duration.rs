use crate::{CodecError, Decoder, Encoder, program_tags::unknown};
use vizier_rules::DurationKind;

/// # Errors
/// [`CodecError::Capacity`] for an oversized condition list.
pub fn encode_duration_kind<E: From<CodecError>>(
    encoder: &mut Encoder<E>,
    value: &DurationKind,
) -> Result<(), E> {
    match value {
        DurationKind::UntilNextTurn { player } => {
            encoder.u8(8);
            encoder.u8(match player {
                vizier_rules::DurationPlayer::EffectController => 1,
                vizier_rules::DurationPlayer::PermittedPlayer => 2,
            });
        }
        DurationKind::UntilEndOfTurn => encoder.u8(1),
        DurationKind::UntilEndOfCombat => encoder.u8(2),
        DurationKind::WhileSource => encoder.u8(3),
        DurationKind::Permanent => encoder.u8(4),
        DurationKind::WhileSourceRemainsTapped => encoder.u8(5),
        DurationKind::WhileConditions(conditions) => {
            encoder.u8(6);
            encoder.len(conditions.len())?;
            for condition in conditions {
                encode_duration_condition(encoder, *condition);
            }
        }
        DurationKind::UntilNextStep { player, step } => {
            encoder.u8(7);
            encoder.u8(match player {
                vizier_rules::DurationPlayer::EffectController => 1,
                vizier_rules::DurationPlayer::PermittedPlayer => 2,
            });
            encoder.u8(step.tag());
        }
        DurationKind::DuringNextTurn { capture } => {
            encoder.u8(9);
            encoder.u16(*capture);
        }
        DurationKind::UntilOccurrence(event) => {
            encoder.u8(29);
            encoder.u8(event.tag());
        }
    }
    Ok(())
}

/// # Errors
/// [`CodecError::UnknownTag`] for an unknown duration, condition, object or
/// characteristic.
pub fn decode_duration_kind<E: From<CodecError>>(
    decoder: &mut Decoder<'_, E>,
) -> Result<DurationKind, E> {
    let tag = decoder.u8()?;
    Ok(match tag {
        8 => DurationKind::UntilNextTurn {
            player: match decoder.u8()? {
                1 => vizier_rules::DurationPlayer::EffectController,
                2 => vizier_rules::DurationPlayer::PermittedPlayer,
                value => return Err(unknown("duration_player", value)),
            },
        },
        1 => DurationKind::UntilEndOfTurn,
        2 => DurationKind::UntilEndOfCombat,
        3 => DurationKind::WhileSource,
        4 => DurationKind::Permanent,
        5 => DurationKind::WhileSourceRemainsTapped,
        6 => DurationKind::WhileConditions(decoder.vec(decode_duration_condition)?),
        7 => DurationKind::UntilNextStep {
            player: match decoder.u8()? {
                1 => vizier_rules::DurationPlayer::EffectController,
                2 => vizier_rules::DurationPlayer::PermittedPlayer,
                value => return Err(unknown("duration_player", value)),
            },
            step: {
                let tag = decoder.u8()?;
                vizier_rules::DurationStep::from_tag(tag)
                    .ok_or_else(|| unknown("duration_step", tag))?
            },
        },
        9 => DurationKind::DuringNextTurn {
            capture: decoder.u16()?,
        },
        29 => {
            let event = decoder.u8()?;
            DurationKind::UntilOccurrence(
                vizier_rules::DurationEvent::from_tag(event)
                    .ok_or_else(|| unknown("duration_event", event))?,
            )
        }
        _ => return Err(unknown("duration_kind", tag)),
    })
}

fn encode_duration_condition<E: From<CodecError>>(
    encoder: &mut Encoder<E>,
    value: vizier_rules::DurationCondition,
) {
    match value {
        vizier_rules::DurationCondition::ObjectHasCounter { object, counter } => {
            encoder.u8(4);
            encode_duration_object(encoder, object);
            encoder.u8(counter.tag());
        }
        vizier_rules::DurationCondition::ObjectIsTapped { object } => {
            encoder.u8(1);
            encode_duration_object(encoder, object);
        }
        vizier_rules::DurationCondition::ObjectControlledBy { object, player } => {
            encoder.u8(2);
            encode_duration_object(encoder, object);
            encoder.u8(match player {
                vizier_rules::DurationPlayer::EffectController => 1,
                vizier_rules::DurationPlayer::PermittedPlayer => 2,
            });
        }
        vizier_rules::DurationCondition::ObjectInState { object, fact } => {
            encoder.u8(5);
            encode_duration_object(encoder, object);
            encoder.u8(fact.tag());
        }
        vizier_rules::DurationCondition::CompareCharacteristics {
            left_object,
            left,
            comparison,
            right_object,
            right,
        } => {
            encoder.u8(3);
            encode_duration_object(encoder, left_object);
            encoder.u8(match left {
                vizier_rules::DurationCharacteristic::Power => 1,
            });
            encoder.u8(match comparison {
                vizier_rules::DurationComparison::LessThanOrEqual => 1,
            });
            encode_duration_object(encoder, right_object);
            encoder.u8(match right {
                vizier_rules::DurationCharacteristic::Power => 1,
            });
        }
    }
}

fn decode_duration_condition<E: From<CodecError>>(
    decoder: &mut Decoder<'_, E>,
) -> Result<vizier_rules::DurationCondition, E> {
    Ok(match decoder.u8()? {
        4 => vizier_rules::DurationCondition::ObjectHasCounter {
            object: decode_duration_object(decoder.u8()?)?,
            counter: {
                let tag = decoder.u8()?;
                vizier_rules::CounterKind::from_runtime_tag(i64::from(tag))
                    .ok_or_else(|| unknown("counter kind", tag))?
            },
        },
        1 => vizier_rules::DurationCondition::ObjectIsTapped {
            object: decode_duration_object(decoder.u8()?)?,
        },
        2 => vizier_rules::DurationCondition::ObjectControlledBy {
            object: decode_duration_object(decoder.u8()?)?,
            player: match decoder.u8()? {
                1 => vizier_rules::DurationPlayer::EffectController,
                2 => vizier_rules::DurationPlayer::PermittedPlayer,
                value => return Err(unknown("duration_player", value)),
            },
        },
        3 => vizier_rules::DurationCondition::CompareCharacteristics {
            left_object: decode_duration_object(decoder.u8()?)?,
            left: decode_duration_characteristic(decoder.u8()?)?,
            comparison: match decoder.u8()? {
                1 => vizier_rules::DurationComparison::LessThanOrEqual,
                value => return Err(unknown("duration_comparison", value)),
            },
            right_object: decode_duration_object(decoder.u8()?)?,
            right: decode_duration_characteristic(decoder.u8()?)?,
        },
        5 => vizier_rules::DurationCondition::ObjectInState {
            object: decode_duration_object(decoder.u8()?)?,
            fact: {
                let tag = decoder.u8()?;
                vizier_rules::ObjectStateFact::from_tag(tag)
                    .ok_or_else(|| unknown("object state fact", tag))?
            },
        },
        value => return Err(unknown("duration_condition", value)),
    })
}

fn encode_duration_object<E: From<CodecError>>(
    encoder: &mut Encoder<E>,
    value: vizier_rules::DurationObject,
) {
    encoder.u8(match value {
        vizier_rules::DurationObject::Source => 1,
        vizier_rules::DurationObject::Affected => 2,
    });
}

fn decode_duration_object(value: u8) -> Result<vizier_rules::DurationObject, CodecError> {
    match value {
        1 => Ok(vizier_rules::DurationObject::Source),
        2 => Ok(vizier_rules::DurationObject::Affected),
        value => Err(unknown("duration_object", value)),
    }
}

fn decode_duration_characteristic(
    value: u8,
) -> Result<vizier_rules::DurationCharacteristic, CodecError> {
    match value {
        1 => Ok(vizier_rules::DurationCharacteristic::Power),
        value => Err(unknown("duration_characteristic", value)),
    }
}

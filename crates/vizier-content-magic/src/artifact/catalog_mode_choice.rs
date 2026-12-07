//! Modal catalog encoding. Optional flags preserve non-Spree catalog bytes.
use super::{
    ArtifactError, Decoder, Encoder, ModeChoiceDefinition, ModeDefinition, additional_cost,
    decode_id, decode_ids, decode_target, encode_id, encode_ids, encode_target, encode_vec,
};

use super::values::{decode_resolution_object_choice, encode_resolution_object_choice};

const RESOLUTION_OBJECT_CHOICE: u32 = 1 << 29;

pub(super) fn encode(
    encoder: &mut Encoder,
    choice: &ModeChoiceDefinition,
) -> Result<(), ArtifactError> {
    encoder.u16(
        choice.minimum
            | if choice.escalate.is_some() { 1 << 8 } else { 0 }
            | if choice.awaken.is_some() { 1 << 12 } else { 0 }
            | if choice.commander_both { 1 << 11 } else { 0 }
            | if choice.allow_repetition { 1 << 10 } else { 0 }
            | if choice.cleave.is_some() { 1 << 9 } else { 0 }
            | if choice.overload.is_some() {
                1 << 14
            } else {
                0
            }
            | if choice.entwine.is_some() { 1 << 15 } else { 0 }
            | if choice.spree_costs.is_empty() {
                0
            } else {
                1 << 13
            },
    );
    if let Some(awaken) = &choice.awaken {
        encode_id(encoder, awaken.mana_cost);
        encoder.u16(awaken.amount);
    }
    if let Some(cost) = &choice.cleave {
        encode_id(encoder, cost.mana_cost);
        encode_id(encoder, cost.mechanic);
    }
    if let Some(cost) = choice.overload {
        encode_id(encoder, cost);
    }
    if let Some(cost) = &choice.entwine {
        encode_id(encoder, cost.mana_cost);
        encode_vec(encoder, &cost.additional_costs, additional_cost::encode)?;
    }
    if let Some(cost) = &choice.escalate {
        encode_id(encoder, cost.mana_cost);
        encode_vec(encoder, &cost.additional_costs, additional_cost::encode)?;
    }
    if !choice.spree_costs.is_empty() {
        encode_ids(encoder, &choice.spree_costs)?;
    }
    encoder.u16(choice.maximum);
    encode_vec(encoder, &choice.modes, |encoder, mode| {
        encoder.u32(
            mode.ordinal
                | if mode.resolution_object_choice.is_some() {
                    RESOLUTION_OBJECT_CHOICE
                } else {
                    0
                }
                | if mode.continuous_programs.is_empty() {
                    0
                } else {
                    1 << 30
                }
                | if mode.token_definitions.is_empty() {
                    0
                } else {
                    1 << 31
                },
        );
        encode_vec(encoder, &mode.targets, encode_target)?;
        encode_id(encoder, mode.program);
        if !mode.continuous_programs.is_empty() {
            encode_ids(encoder, &mode.continuous_programs)?;
        }
        if !mode.token_definitions.is_empty() {
            encode_ids(encoder, &mode.token_definitions)?;
        }
        if let Some(choice) = mode.resolution_object_choice.as_deref() {
            encode_resolution_object_choice(encoder, Some(choice))?;
        }
        Ok(())
    })
}

pub(super) fn decode(decoder: &mut Decoder<'_>) -> Result<ModeChoiceDefinition, ArtifactError> {
    let minimum = decoder.u16()?;
    let awaken = if minimum & (1 << 12) != 0 {
        Some(crate::AwakenDefinition {
            mana_cost: decode_id(decoder)?,
            amount: decoder.u16()?,
        })
    } else {
        None
    };
    let cleave = if minimum & (1 << 9) != 0 {
        Some(crate::CleaveDefinition {
            mana_cost: decode_id(decoder)?,
            mechanic: decode_id(decoder)?,
        })
    } else {
        None
    };
    let overload = if minimum & (1 << 14) != 0 {
        Some(decode_id(decoder)?)
    } else {
        None
    };
    let entwine = if minimum & (1 << 15) != 0 {
        Some(crate::EntwineDefinition {
            mana_cost: decode_id(decoder)?,
            additional_costs: decoder.vec(additional_cost::decode)?,
        })
    } else {
        None
    };
    Ok(ModeChoiceDefinition {
        commander_both: minimum & (1 << 11) != 0,
        allow_repetition: minimum & (1 << 10) != 0,
        escalate: if minimum & (1 << 8) != 0 {
            Some(crate::EntwineDefinition {
                mana_cost: decode_id(decoder)?,
                additional_costs: decoder.vec(additional_cost::decode)?,
            })
        } else {
            None
        },
        spree_costs: if minimum & (1 << 13) != 0 {
            decode_ids(decoder)?
        } else {
            Vec::new()
        },
        awaken,
        cleave,
        overload,
        entwine,
        minimum: minimum
            & !((1 << 15)
                | (1 << 14)
                | (1 << 13)
                | (1 << 12)
                | (1 << 11)
                | (1 << 10)
                | (1 << 9)
                | (1 << 8)),
        maximum: decoder.u16()?,
        modes: decoder.vec(|decoder| {
            let ordinal = decoder.u32()?;
            let targets = decoder.vec(decode_target)?;
            let program = decode_id(decoder)?;
            let continuous_programs = if ordinal & (1 << 30) != 0 {
                decode_ids(decoder)?
            } else {
                Vec::new()
            };
            let token_definitions = if ordinal & (1 << 31) != 0 {
                decode_ids(decoder)?
            } else {
                Vec::new()
            };
            let resolution_object_choice = if ordinal & RESOLUTION_OBJECT_CHOICE != 0 {
                Some(Box::new(
                    decode_resolution_object_choice(decoder)?
                        .ok_or(ArtifactError::InvalidReference)?,
                ))
            } else {
                None
            };
            Ok(ModeDefinition {
                continuous_programs,
                token_definitions,
                ordinal: ordinal & !((1 << 31) | (1 << 30) | RESOLUTION_OBJECT_CHOICE),
                targets,
                resolution_object_choice,
                program,
            })
        })?,
    })
}

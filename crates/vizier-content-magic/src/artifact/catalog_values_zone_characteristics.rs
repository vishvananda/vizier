//! Codec for subtype- and mana-value-bounded zone-card targets.
use super::{
    ArtifactError, Decoder, Encoder, ability_zone_tag, decode_ability_zone, decode_ids, encode_ids,
};
use crate::TargetPredicate;
pub(super) fn encode(
    encoder: &mut Encoder,
    predicate: &TargetPredicate,
) -> Result<(), ArtifactError> {
    match predicate {
        TargetPredicate::SourceControllerZoneCreatureCardsWithAnySubtype { zone, subtypes } => {
            encoder.u8(76);
            encoder.u8(ability_zone_tag(*zone));
            encode_ids(encoder, subtypes)?;
        }
        TargetPredicate::SourceControllerZoneCardsWithAnySubtype { zone, subtypes } => {
            encoder.u8(88);
            encoder.u8(ability_zone_tag(*zone));
            encode_ids(encoder, subtypes)?;
        }
        crate::TargetPredicate::SourceControllerZoneCardsWithTypesAndManaValue {
            zone,
            card_types,
            maximum_mana_value,
        } => {
            encoder.u8(75);
            encoder.u8(ability_zone_tag(*zone));
            encode_ids(encoder, card_types)?;
            encoder.u32(*maximum_mana_value);
        }
        crate::TargetPredicate::ZoneCards {
            zone,
            card_types,
            required_supertypes,
            required_subtypes,
        } => super::super::target_encode::encode_zone_cards(
            encoder,
            *zone,
            card_types,
            required_supertypes,
            required_subtypes,
        )?,

        crate::TargetPredicate::SourceControllerZoneCardsWithSubtypesAndManaValue {
            zone,
            card_types,
            required_subtypes,
            maximum_mana_value,
        } => {
            encoder.u8(if card_types.is_empty() { 71 } else { 81 });
            encoder.u8(ability_zone_tag(*zone));
            if !card_types.is_empty() {
                encode_ids(encoder, card_types)?;
            }
            encode_ids(encoder, required_subtypes)?;
            encoder.u32(*maximum_mana_value);
        }
        _ => return Err(ArtifactError::InvalidReference),
    }
    Ok(())
}
pub(super) fn decode(decoder: &mut Decoder<'_>) -> Result<TargetPredicate, ArtifactError> {
    Ok(
        TargetPredicate::SourceControllerZoneCardsWithSubtypesAndManaValue {
            zone: decode_ability_zone(decoder.u8()?)?,
            card_types: Vec::new(),
            required_subtypes: decode_ids(decoder)?,
            maximum_mana_value: decoder.u32()?,
        },
    )
}

pub(super) fn decode_types(decoder: &mut Decoder<'_>) -> Result<TargetPredicate, ArtifactError> {
    Ok(
        TargetPredicate::SourceControllerZoneCardsWithTypesAndManaValue {
            zone: decode_ability_zone(decoder.u8()?)?,
            card_types: decode_ids(decoder)?,
            maximum_mana_value: decoder.u32()?,
        },
    )
}

pub(super) fn decode_any_subtype(
    decoder: &mut Decoder<'_>,
) -> Result<TargetPredicate, ArtifactError> {
    Ok(
        TargetPredicate::SourceControllerZoneCreatureCardsWithAnySubtype {
            zone: decode_ability_zone(decoder.u8()?)?,
            subtypes: decode_ids(decoder)?,
        },
    )
}

pub(super) fn decode_any_zone_subtype(
    decoder: &mut Decoder<'_>,
) -> Result<TargetPredicate, ArtifactError> {
    Ok(TargetPredicate::SourceControllerZoneCardsWithAnySubtype {
        zone: decode_ability_zone(decoder.u8()?)?,
        subtypes: decode_ids(decoder)?,
    })
}

pub(super) fn decode_types_and_subtypes(
    decoder: &mut Decoder<'_>,
) -> Result<TargetPredicate, ArtifactError> {
    Ok(
        TargetPredicate::SourceControllerZoneCardsWithSubtypesAndManaValue {
            zone: decode_ability_zone(decoder.u8()?)?,
            card_types: decode_ids(decoder)?,
            required_subtypes: decode_ids(decoder)?,
            maximum_mana_value: decoder.u32()?,
        },
    )
}

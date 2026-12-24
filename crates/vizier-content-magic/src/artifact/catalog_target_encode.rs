use super::{
    AbilityZone, ArtifactError, Encoder, ability_zone_tag,
    values::{encode_ids, encode_number},
};

pub(super) fn encode_numeric_comparison(
    encoder: &mut Encoder,
    comparison: &crate::TargetNumericComparison,
) -> Result<(), ArtifactError> {
    if comparison.role == crate::TargetObjectRole::Spell
        && comparison.required_types.is_empty()
        && comparison.value == crate::TargetNumericValue::ManaValue
        && comparison.comparison == crate::TargetComparison::Equal
    {
        encoder.u8(17);
        encode_number(encoder, &comparison.operand, 0)?;
    } else {
        encoder.u8(28);
        encoder.u8(match comparison.role {
            crate::TargetObjectRole::Spell => 1,
            crate::TargetObjectRole::Permanent => 2,
        });
        encode_ids(encoder, &comparison.required_types)?;
        match comparison.value {
            crate::TargetNumericValue::ManaValue => encoder.u8(1),
            crate::TargetNumericValue::Power => encoder.u8(2),
            crate::TargetNumericValue::Toughness => encoder.u8(4),
            crate::TargetNumericValue::Counter(kind) => {
                encoder.u8(3);
                encoder.u8(super::counter_kind_tag(kind));
            }
        }
        encoder.u8(match comparison.comparison {
            crate::TargetComparison::LessThan => 1,
            crate::TargetComparison::LessThanOrEqual => 2,
            crate::TargetComparison::Equal => 3,
            crate::TargetComparison::GreaterThanOrEqual => 4,
        });
        encode_number(encoder, &comparison.operand, 0)?;
    }
    Ok(())
}

pub(super) fn encode_zone_cards(
    encoder: &mut Encoder,
    zone: AbilityZone,
    card_types: &[crate::CardTypeId],
    required_supertypes: &[crate::SupertypeId],
    required_subtypes: &[crate::SubtypeId],
) -> Result<(), ArtifactError> {
    encoder.u8(if required_supertypes.is_empty() {
        if required_subtypes.is_empty() { 26 } else { 46 }
    } else {
        56
    });
    encoder.u8(ability_zone_tag(zone));
    encode_ids(encoder, card_types)?;
    if !required_supertypes.is_empty() {
        encode_ids(encoder, required_supertypes)?;
        encode_ids(encoder, required_subtypes)?;
    } else if !required_subtypes.is_empty() {
        encode_ids(encoder, required_subtypes)?;
    }
    Ok(())
}

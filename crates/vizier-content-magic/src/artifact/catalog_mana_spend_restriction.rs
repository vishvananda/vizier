use super::{ArtifactError, Decoder, Encoder, decode_id, encode_id, unknown};

pub(super) fn encode(
    encoder: &mut Encoder,
    restrictions: &[crate::ManaSpendRestrictionDefinition],
) -> Result<(), ArtifactError> {
    encoder.len(restrictions.len())?;
    for restriction in restrictions {
        match restriction {
            crate::ManaSpendRestrictionDefinition::CastSpellWithCardType(card_type) => {
                encoder.u8(1);
                encode_id(encoder, *card_type);
            }
            crate::ManaSpendRestrictionDefinition::ActivateAbilityOfCardType(card_type) => {
                encoder.u8(2);
                encode_id(encoder, *card_type);
            }
            crate::ManaSpendRestrictionDefinition::CastSpellWithCardTypeOrNonSpellCosts(
                card_type,
            ) => {
                encoder.u8(4);
                encode_id(encoder, *card_type);
            }
            crate::ManaSpendRestrictionDefinition::PayCumulativeUpkeep => encoder.u8(3),
            crate::ManaSpendRestrictionDefinition::CastEquipmentOrActivateEquip => encoder.u8(5),
            crate::ManaSpendRestrictionDefinition::NotForGenericCosts => encoder.u8(6),
            crate::ManaSpendRestrictionDefinition::CastAnySpell => encoder.u8(7),
            crate::ManaSpendRestrictionDefinition::ActivateAbility => encoder.u8(8),
        }
    }
    Ok(())
}

pub(super) fn decode(
    decoder: &mut Decoder<'_>,
) -> Result<Vec<crate::ManaSpendRestrictionDefinition>, ArtifactError> {
    decoder.vec(|decoder| match decoder.u8()? {
        1 => Ok(crate::ManaSpendRestrictionDefinition::CastSpellWithCardType(decode_id(decoder)?)),
        2 => Ok(
            crate::ManaSpendRestrictionDefinition::ActivateAbilityOfCardType(decode_id(decoder)?),
        ),
        3 => Ok(crate::ManaSpendRestrictionDefinition::PayCumulativeUpkeep),
        4 => Ok(
            crate::ManaSpendRestrictionDefinition::CastSpellWithCardTypeOrNonSpellCosts(decode_id(
                decoder,
            )?),
        ),
        5 => Ok(crate::ManaSpendRestrictionDefinition::CastEquipmentOrActivateEquip),
        6 => Ok(crate::ManaSpendRestrictionDefinition::NotForGenericCosts),
        7 => Ok(crate::ManaSpendRestrictionDefinition::CastAnySpell),
        8 => Ok(crate::ManaSpendRestrictionDefinition::ActivateAbility),
        tag => Err(unknown("mana spend restriction", tag)),
    })
}

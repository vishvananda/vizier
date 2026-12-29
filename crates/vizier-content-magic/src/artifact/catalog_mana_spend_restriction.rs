use super::{ArtifactError, Decoder, Encoder, decode_id, encode_id, unknown};
use crate::{
    ManaColor, ManaRiderEffect, ManaRiderSpell, ManaSpendAtom, ManaSpendFact, ManaSpendQuality,
    ManaSpendSubjectFact,
};

// Tags 1 to 5 and 7 to 12 named older restriction forms. They are retired:
// they do not decode and take no new meaning.
pub(super) fn encode(
    encoder: &mut Encoder,
    restrictions: &[crate::ManaSpendRestrictionDefinition],
) -> Result<(), ArtifactError> {
    encoder.len(restrictions.len())?;
    for restriction in restrictions {
        match restriction {
            crate::ManaSpendRestrictionDefinition::NotForGenericCosts => encoder.u8(6),
            crate::ManaSpendRestrictionDefinition::Term(term) => {
                encoder.u8(13);
                encode_term(encoder, *term);
            }
            crate::ManaSpendRestrictionDefinition::Rider(rider) => {
                encoder.u8(14);
                encode_rider(encoder, *rider);
            }
            crate::ManaSpendRestrictionDefinition::ProducedBy(producer) => {
                encoder.u8(15);
                encoder.u8(match producer {
                    crate::ManaProducer::BasicLand => 1,
                    crate::ManaProducer::Creature => 2,
                });
            }
        }
    }
    Ok(())
}

pub(super) fn decode(
    decoder: &mut Decoder<'_>,
) -> Result<Vec<crate::ManaSpendRestrictionDefinition>, ArtifactError> {
    decoder.vec(|decoder| match decoder.u8()? {
        6 => Ok(crate::ManaSpendRestrictionDefinition::NotForGenericCosts),
        13 => Ok(crate::ManaSpendRestrictionDefinition::Term(decode_term(
            decoder,
        )?)),
        14 => Ok(crate::ManaSpendRestrictionDefinition::Rider(decode_rider(
            decoder,
        )?)),
        15 => Ok(crate::ManaSpendRestrictionDefinition::ProducedBy(
            match decoder.u8()? {
                1 => crate::ManaProducer::BasicLand,
                2 => crate::ManaProducer::Creature,
                tag => return Err(unknown("mana producer", tag)),
            },
        )),
        tag => Err(unknown("mana spend restriction", tag)),
    })
}

fn encode_quality(encoder: &mut Encoder, quality: ManaSpendQuality) {
    match quality {
        ManaSpendQuality::Any => encoder.u8(0),
        ManaSpendQuality::CardType(id) => {
            encoder.u8(1);
            encode_id(encoder, id);
        }
        ManaSpendQuality::Subtype(id) => {
            encoder.u8(2);
            encode_id(encoder, id);
        }
        ManaSpendQuality::Supertype(id) => {
            encoder.u8(3);
            encode_id(encoder, id);
        }
        ManaSpendQuality::Color(color) => {
            encoder.u8(4);
            encoder.u8(color.runtime_bit());
        }
        ManaSpendQuality::Colorless => encoder.u8(5),
        ManaSpendQuality::Multicolored => encoder.u8(6),
        ManaSpendQuality::Fact(fact) => {
            encoder.u8(7);
            encode_fact(encoder, fact);
        }
    }
}

fn encode_card_type(encoder: &mut Encoder, card_type: Option<crate::CardTypeId>) {
    match card_type {
        None => encoder.u8(0),
        Some(id) => {
            encoder.u8(1);
            encode_id(encoder, id);
        }
    }
}

fn encode_fact(encoder: &mut Encoder, fact: ManaSpendFact) {
    encoder.u8(fact.tag());
    match fact {
        ManaSpendFact::ManaValueAtLeast(value) => encoder.u16(value),
        ManaSpendFact::ExactColorCount(value) => encoder.u8(value),
        ManaSpendFact::VariableCost
        | ManaSpendFact::NoAbilities
        | ManaSpendFact::Commander
        | ManaSpendFact::ChosenCreatureType => {}
    }
}

fn decode_fact(decoder: &mut Decoder<'_>) -> Result<ManaSpendFact, ArtifactError> {
    Ok(match decoder.u8()? {
        2 => ManaSpendFact::ManaValueAtLeast(decoder.u16()?),
        3 => ManaSpendFact::VariableCost,
        4 => ManaSpendFact::NoAbilities,
        5 => ManaSpendFact::Commander,
        6 => ManaSpendFact::ChosenCreatureType,
        7 => {
            let count = decoder.u8()?;
            if count > 5 {
                return Err(unknown("mana color count", count));
            }
            ManaSpendFact::ExactColorCount(count)
        }
        tag => return Err(unknown("mana spend fact", tag)),
    })
}

fn decode_quality(decoder: &mut Decoder<'_>) -> Result<ManaSpendQuality, ArtifactError> {
    Ok(match decoder.u8()? {
        0 => ManaSpendQuality::Any,
        1 => ManaSpendQuality::CardType(decode_id(decoder)?),
        2 => ManaSpendQuality::Subtype(decode_id(decoder)?),
        3 => ManaSpendQuality::Supertype(decode_id(decoder)?),
        4 => {
            let bit = decoder.u8()?;
            ManaSpendQuality::Color(
                ManaColor::from_runtime_bit(bit).ok_or_else(|| unknown("mana spend color", bit))?,
            )
        }
        5 => ManaSpendQuality::Colorless,
        6 => ManaSpendQuality::Multicolored,
        7 => ManaSpendQuality::Fact(decode_fact(decoder)?),
        tag => return Err(unknown("mana spend quality", tag)),
    })
}

fn decode_card_type(decoder: &mut Decoder<'_>) -> Result<Option<crate::CardTypeId>, ArtifactError> {
    match decoder.u8()? {
        0 => Ok(None),
        1 => Ok(Some(decode_id(decoder)?)),
        tag => Err(unknown("mana spend card type", tag)),
    }
}

fn decode_flag(decoder: &mut Decoder<'_>) -> Result<bool, ArtifactError> {
    match decoder.u8()? {
        0 => Ok(false),
        1 => Ok(true),
        tag => Err(unknown("mana spend flag", tag)),
    }
}

fn encode_term(encoder: &mut Encoder, term: crate::ManaSpendTerm<ManaSpendQuality>) {
    encoder.u8(term.group);
    encoder.u8(term.payments);
    encoder.u8(u8::from(term.negated));
    match term.atom {
        ManaSpendAtom::Quality(quality) => {
            encoder.u8(1);
            encode_quality(encoder, quality);
        }
        ManaSpendAtom::Subject(fact) => {
            encoder.u8(2);
            encoder.u8(fact.tag());
        }
    }
}

fn decode_term(
    decoder: &mut Decoder<'_>,
) -> Result<crate::ManaSpendTerm<ManaSpendQuality>, ArtifactError> {
    let group = decoder.u8()?;
    let payments = decoder.u8()?;
    let negated = decode_flag(decoder)?;
    let atom = match decoder.u8()? {
        1 => ManaSpendAtom::Quality(decode_quality(decoder)?),
        2 => {
            let tag = decoder.u8()?;
            ManaSpendAtom::Subject(
                ManaSpendSubjectFact::from_tag(tag)
                    .ok_or_else(|| unknown("mana spend subject fact", tag))?,
            )
        }
        tag => return Err(unknown("mana spend atom", tag)),
    };
    Ok(crate::ManaSpendTerm {
        group,
        payments,
        negated,
        atom,
    })
}

fn encode_rider(
    encoder: &mut Encoder,
    rider: crate::ManaSpendRider<ManaSpendQuality, crate::CardTypeId>,
) {
    encoder.u8(rider.effect.tag());
    match rider.spell {
        None => encoder.u8(0),
        Some(spell) => {
            encoder.u8(1);
            encoder.u8(u8::from(spell.negated));
            encode_quality(encoder, spell.quality);
            encode_card_type(encoder, spell.card_type);
        }
    }
}

fn decode_rider(
    decoder: &mut Decoder<'_>,
) -> Result<crate::ManaSpendRider<ManaSpendQuality, crate::CardTypeId>, ArtifactError> {
    let tag = decoder.u8()?;
    let effect = ManaRiderEffect::from_tag(tag).ok_or_else(|| unknown("mana rider effect", tag))?;
    let spell = if decode_flag(decoder)? {
        Some(ManaRiderSpell {
            negated: decode_flag(decoder)?,
            quality: decode_quality(decoder)?,
            card_type: decode_card_type(decoder)?,
        })
    } else {
        None
    };
    Ok(crate::ManaSpendRider { effect, spell })
}

#[cfg(test)]
mod exact_color_count_tests {
    use super::*;

    #[test]
    fn catalog_color_count_codec_rejects_invalid_and_unknown_tags() {
        for count in 0..=5 {
            let mut encoder = Encoder::default();
            encode_fact(&mut encoder, ManaSpendFact::ExactColorCount(count));
            let bytes = encoder.finish();
            assert_eq!(
                decode_fact(&mut Decoder::new(&bytes).unwrap()).unwrap(),
                ManaSpendFact::ExactColorCount(count)
            );
        }
        assert!(decode_fact(&mut Decoder::new(&[7, 6]).unwrap()).is_err());
        assert!(decode_fact(&mut Decoder::new(&[7, 255]).unwrap()).is_err());
        assert!(decode_fact(&mut Decoder::new(&[7]).unwrap()).is_err());
        assert!(decode_fact(&mut Decoder::new(&[8]).unwrap()).is_err());
    }
}

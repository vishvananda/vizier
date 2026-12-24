//! New payment encodings keep the existing cost tag space stable.
use super::ArtifactError;
use crate::artifact::codec::Encoder;
use crate::{CardTypeId, NumberExpr, TargetPredicate};

pub(super) fn exile(
    encoder: &mut Encoder,
    count: u16,
    card_types: &[CardTypeId],
    exclude_source: bool,
) -> Result<(), ArtifactError> {
    // Untyped costs keep their published bytes; a typed pool has its own tag.
    if card_types.is_empty() {
        encoder.u8(if exclude_source { 23 } else { 43 });
        encoder.u16(count);
        Ok(())
    } else {
        encoder.u8(49);
        encoder.u16(count);
        encoder.bool(exclude_source);
        super::super::values::encode_ids(encoder, card_types)
    }
}

pub(super) fn gain(
    encoder: &mut Encoder,
    recipient: &TargetPredicate,
    amount: &NumberExpr,
) -> Result<(), ArtifactError> {
    encoder.u8(41);
    super::super::values::encode_target_predicate(encoder, recipient)?;
    super::super::values::encode_number(encoder, amount, 0)
}

/// Fixed life costs retain their published bytes; expressions carry a separate tag.
pub(super) fn pay_life(encoder: &mut Encoder, count: &NumberExpr) -> Result<(), ArtifactError> {
    if let NumberExpr::Constant(value) = count
        && let Ok(value) = u32::try_from(*value)
    {
        encoder.u8(5);
        encoder.u32(value);
        Ok(())
    } else {
        encoder.u8(10);
        super::super::values::encode_number(encoder, count, 0)
    }
}

#[cfg(test)]
pub(in crate::artifact::catalog) mod tests {
    use super::*;
    use crate::AdditionalCostDefinition;
    use crate::artifact::codec::Decoder;

    pub(in crate::artifact::catalog) fn ordinary_exile_and_gain_append_tags_preserving_existing_other_exile()
     {
        for (cost, tag) in [
            (
                AdditionalCostDefinition::ExileCardsFromYourGraveyard {
                    count: 4,
                    card_types: Vec::new(),
                    exclude_source: true,
                },
                23,
            ),
            (
                AdditionalCostDefinition::ExileCardsFromYourGraveyard {
                    count: 4,
                    card_types: Vec::new(),
                    exclude_source: false,
                },
                43,
            ),
            (
                AdditionalCostDefinition::GainLife {
                    recipient: TargetPredicate::OpponentPlayer,
                    amount: NumberExpr::Constant(5),
                },
                41,
            ),
        ] {
            let mut encoder = Encoder::default();
            super::super::encode(&mut encoder, &cost).unwrap();
            let bytes = encoder.finish();
            assert_eq!(bytes[0], tag);
            let mut decoder = Decoder::new(&bytes).unwrap();
            assert_eq!(super::super::decode(&mut decoder).unwrap(), cost);
            decoder.finish().unwrap();
        }
        assert!(super::super::decode(&mut Decoder::new(&[255]).unwrap()).is_err());
    }
}

//! The stable catalog encoding of the optional mana-for-flash cost.
use super::ArtifactError;
use crate::{ManaCostExpr, artifact::codec::Encoder};
pub(super) fn encode(encoder: &mut Encoder, mana: &ManaCostExpr) -> Result<(), ArtifactError> {
    encoder.u8(38);
    super::encode_cost(encoder, mana)
}

#[cfg(test)]
pub(super) mod tests {
    use super::super::{ArtifactError, Decoder, Encoder, additional_cost};
    use crate::{AdditionalCostDefinition, ManaCostExpr, ManaKind, ManaSymbol};
    pub(crate) fn mana_flash_uses_a_distinct_tag_and_preserves_unknown_refusal() {
        let cost = AdditionalCostDefinition::Flash(ManaCostExpr {
            symbols: vec![ManaSymbol::Generic(2), ManaSymbol::Kind(ManaKind::Blue)],
        });
        let mut encoder = Encoder::default();
        additional_cost::encode(&mut encoder, &cost).unwrap();
        let bytes = encoder.finish();
        assert_eq!(bytes[0], 38);
        let mut decoder = Decoder::new(&bytes).unwrap();
        assert_eq!(additional_cost::decode(&mut decoder).unwrap(), cost);
        decoder.finish().unwrap();
        assert_eq!(
            additional_cost::decode(&mut Decoder::new(&[38]).unwrap()),
            Err(ArtifactError::Truncated)
        );
        let mut attached_encoder = Encoder::default();
        additional_cost::encode(
            &mut attached_encoder,
            &AdditionalCostDefinition::SacrificeAttachedCreature,
        )
        .unwrap();
        assert_eq!(attached_encoder.finish(), vec![40]);
        assert_eq!(
            additional_cost::decode(&mut Decoder::new(&[40]).unwrap()).unwrap(),
            AdditionalCostDefinition::SacrificeAttachedCreature
        );
        let placement = AdditionalCostDefinition::PutSourceCounters {
            counter: crate::CounterKind::MinusOneMinusOne,
            count: 1,
        };
        let mut encoder = Encoder::default();
        additional_cost::encode(&mut encoder, &placement).unwrap();
        let bytes = encoder.finish();
        assert_eq!(bytes[0], 44);
        let mut decoder = Decoder::new(&bytes).unwrap();
        assert_eq!(additional_cost::decode(&mut decoder).unwrap(), placement);
        decoder.finish().unwrap();
        assert_eq!(
            additional_cost::decode(&mut Decoder::new(&[44]).unwrap()),
            Err(ArtifactError::Truncated)
        );
        assert!(matches!(
            additional_cost::decode(&mut Decoder::new(&[255]).unwrap()),
            Err(ArtifactError::UnknownTag { .. })
        ));
    }
}

#![forbid(clippy::wildcard_enum_match_arm)]
use super::{ArtifactError, Decoder, Encoder, unknown};
use crate::LoyaltyCost;

pub(super) fn encode(encoder: &mut Encoder, cost: LoyaltyCost) {
    match cost {
        LoyaltyCost::Fixed(delta) => {
            encoder.u8(1);
            encoder.i64(delta);
        }
        LoyaltyCost::RemoveChosenX => encoder.u8(2),
    }
}

pub(super) fn decode(decoder: &mut Decoder<'_>) -> Result<LoyaltyCost, ArtifactError> {
    match decoder.u8()? {
        1 => Ok(LoyaltyCost::Fixed(decoder.i64()?)),
        2 => Ok(LoyaltyCost::RemoveChosenX),
        tag => Err(unknown("loyalty cost", tag)),
    }
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;
    pub(crate) fn loyalty_tags_round_trip_and_unknown_tags_are_refused() {
        for cost in [
            LoyaltyCost::Fixed(2),
            LoyaltyCost::Fixed(-3),
            LoyaltyCost::Fixed(0),
            LoyaltyCost::RemoveChosenX,
        ] {
            let mut encoder = Encoder::default();
            encode(&mut encoder, cost);
            let bytes = encoder.finish();
            let mut decoder = Decoder::new(&bytes).unwrap();
            assert_eq!(decode(&mut decoder).unwrap(), cost);
            decoder.finish().unwrap();
        }
        for tag in [0, 3, 255] {
            assert!(decode(&mut Decoder::new(&[tag]).unwrap()).is_err());
        }
    }
}

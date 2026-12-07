//! Appended additional-cost tag; existing artifact versions remain integrator-owned.
use crate::artifact::codec::Encoder;
use crate::{ArtifactError, EvidenceRequirement};

pub(super) fn encode(
    encoder: &mut Encoder,
    requirement: EvidenceRequirement,
) -> Result<(), ArtifactError> {
    encoder.u8(39);
    encoder.option(
        match &requirement {
            EvidenceRequirement::Fixed(n) => Some(n),
            EvidenceRequirement::TargetManaValue => None,
        },
        |encoder, n| {
            encoder.u16(*n);
            Ok(())
        },
    )
}

#[cfg(test)]
pub(super) mod tests {
    use crate::artifact::catalog::additional_cost;
    use crate::artifact::codec::{Decoder, Encoder};
    use crate::{AdditionalCostDefinition, ArtifactError, EvidenceRequirement};

    pub(crate) fn evidence_cost_appends_its_tag_and_refuses_malformed_operands() {
        for (requirement, expected) in [
            (EvidenceRequirement::Fixed(4), vec![39, 1, 4, 0]),
            (EvidenceRequirement::TargetManaValue, vec![39, 0]),
        ] {
            let cost = AdditionalCostDefinition::CollectEvidence(requirement);
            let mut encoder = Encoder::default();
            additional_cost::encode(&mut encoder, &cost).unwrap();
            let bytes = encoder.finish();
            assert_eq!(bytes, expected);
            let mut decoder = Decoder::new(&bytes).unwrap();
            assert_eq!(additional_cost::decode(&mut decoder).unwrap(), cost);
            decoder.finish().unwrap();
        }
        for bytes in [&[39][..], &[39, 1], &[39, 1, 4]] {
            assert_eq!(
                additional_cost::decode(&mut Decoder::new(bytes).unwrap()),
                Err(ArtifactError::Truncated)
            );
        }
        assert!(additional_cost::decode(&mut Decoder::new(&[39, 2]).unwrap()).is_err());
        assert!(matches!(
            additional_cost::decode(&mut Decoder::new(&[255]).unwrap()),
            Err(ArtifactError::UnknownTag { .. })
        ));
    }
}

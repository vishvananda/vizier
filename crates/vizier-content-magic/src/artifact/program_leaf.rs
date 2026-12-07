//! Magic's leaves on the shared program codec: queries, actions and
//! contributions from the rules vocabulary.
use super::{
    ArtifactError,
    codec::{Decoder, Encoder},
};
use vizier_content_codec::{
    CodecError,
    program::{Leaf, decode_action_tag, encode_action_tag},
};
use vizier_rules::{ActionKind, ContributionKind, QueryKind};

impl Leaf<ArtifactError> for QueryKind {
    fn encode(self, encoder: &mut Encoder) {
        encoder.u8(self.tag());
    }
    fn decode(decoder: &mut Decoder<'_>) -> Result<Self, ArtifactError> {
        super::ruleset::decode_query_kind(decoder.u8()?)
    }
}
impl Leaf<ArtifactError> for ActionKind {
    fn encode(self, encoder: &mut Encoder) {
        encode_action_tag(encoder, self.tag());
    }
    fn decode(decoder: &mut Decoder<'_>) -> Result<Self, ArtifactError> {
        Self::from_tag(decode_action_tag(decoder)?).ok_or(ArtifactError::InvalidReference)
    }
}
impl Leaf<ArtifactError> for ContributionKind {
    fn encode(self, encoder: &mut Encoder) {
        encoder.u8(self.tag());
    }
    fn decode(decoder: &mut Decoder<'_>) -> Result<Self, ArtifactError> {
        let tag = decoder.u8()?;
        Self::from_tag(tag).ok_or_else(|| CodecError::unknown_tag("contribution_kind", tag).into())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn action_tags_preserve_old_bytes_and_refuse_unknown_or_noncanonical_extensions() {
        for action in ActionKind::ALL {
            let mut encoder = Encoder::default();
            action.encode(&mut encoder);
            let bytes = encoder.finish();
            if action.tag() < 255 {
                assert_eq!(bytes, [action.tag().to_le_bytes()[0]]);
            } else {
                assert_eq!(
                    bytes,
                    [
                        255,
                        action.tag().to_le_bytes()[0],
                        action.tag().to_le_bytes()[1]
                    ]
                );
            }
            let mut decoder = Decoder::new(&bytes).unwrap();
            assert_eq!(ActionKind::decode(&mut decoder).unwrap(), action);
            decoder.finish().unwrap();
        }
        for bytes in [
            &[0][..],
            &[67],
            &[255],
            &[255, 1],
            &[255, 1, 0],
            &[255, 255, 255],
        ] {
            assert!(ActionKind::decode(&mut Decoder::new(bytes).unwrap()).is_err());
        }
    }
}

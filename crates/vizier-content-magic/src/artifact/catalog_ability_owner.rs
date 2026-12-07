use crate::AbilityOwner;

use super::{ArtifactError, Decoder, Encoder, decode_id, encode_id, unknown};

pub(super) fn encode(encoder: &mut Encoder, owner: AbilityOwner) {
    match owner {
        AbilityOwner::Face(id) => {
            encoder.u8(0);
            encode_id(encoder, id);
        }
        AbilityOwner::Token(id) => {
            encoder.u8(1);
            encode_id(encoder, id);
        }
    }
}

pub(super) fn decode(decoder: &mut Decoder<'_>) -> Result<AbilityOwner, ArtifactError> {
    Ok(match decoder.u8()? {
        0 => AbilityOwner::Face(decode_id(decoder)?),
        1 => AbilityOwner::Token(decode_id(decoder)?),
        tag => return Err(unknown("ability owner", tag)),
    })
}

#[cfg(test)]
mod tests {
    use super::{AbilityOwner, ArtifactError, Decoder, Encoder, decode, encode};
    use vizier_core::DenseId;

    #[test]
    fn ability_owner_tags_are_distinct_and_fail_closed() {
        for (tag, owner) in [
            (0, AbilityOwner::Face(DenseId::from_index(7))),
            (1, AbilityOwner::Token(DenseId::from_index(7))),
        ] {
            let mut encoder = Encoder::default();
            encode(&mut encoder, owner);
            let bytes = encoder.finish();
            assert_eq!(bytes, [tag, 7, 0, 0, 0]);
            let mut decoder = Decoder::new(&bytes).expect("owner bytes");
            assert_eq!(decode(&mut decoder).expect("typed owner"), owner);
            decoder.finish().expect("complete owner");
        }
        for tag in 2..=u8::MAX {
            let bytes = [tag, 7, 0, 0, 0];
            let mut decoder = Decoder::new(&bytes).expect("unknown owner bytes");
            assert_eq!(
                decode(&mut decoder),
                Err(ArtifactError::UnknownTag {
                    kind: "ability owner",
                    tag: u32::from(tag),
                })
            );
        }
        for bytes in [&[][..], &[0, 7, 0, 0][..], &[1, 7, 0, 0][..]] {
            let mut decoder = Decoder::new(bytes).expect("truncated owner bytes");
            assert!(decode(&mut decoder).is_err());
        }
    }
}

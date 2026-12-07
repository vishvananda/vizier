use super::{Decoder, Encoder, TypeLine, decode_type_line, encode_type_line};
use crate::{CardTypeId, SubtypeId, SupertypeId};

#[test]
fn type_lists_keep_length_prefixed_id_bytes_across_inline_and_spilled_storage() {
    // Storage and codec checks only: synthetic IDs do not claim catalog admission.
    for length in [0_u32, 1, 2, 3, 8, 24, 128, 1025] {
        let ids = (0..length)
            .map(|index| (index * 7) % 13)
            .collect::<Vec<_>>();
        let line = TypeLine {
            supertypes: ids.iter().copied().map(SupertypeId::from_index).collect(),
            card_types: ids.iter().copied().map(CardTypeId::from_index).collect(),
            subtypes: ids.iter().copied().map(SubtypeId::from_index).collect(),
        };
        let mut expected = Vec::new();
        for _ in 0..3 {
            expected.extend_from_slice(&length.to_le_bytes());
            for id in &ids {
                expected.extend_from_slice(&id.to_le_bytes());
            }
        }
        let mut encoder = Encoder::default();
        encode_type_line(&mut encoder, &line).unwrap();
        assert_eq!(encoder.finish(), expected);
        let mut decoder = Decoder::new(&expected).unwrap();
        assert_eq!(decode_type_line(&mut decoder).unwrap(), line);
        decoder.finish().unwrap();
        let mut truncated = Decoder::new(&expected[..expected.len() - 1]).unwrap();
        assert!(decode_type_line(&mut truncated).is_err());
    }
}

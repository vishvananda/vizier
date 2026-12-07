use crate::codec::MAX_COLLECTION_ITEMS;
use crate::{CodecError, Decoder, Encoder};

#[test]
fn decoded_lists_do_not_retain_spare_catalog_capacity() {
    for length in [0, 1, 2, 3, 4, 5, 17, 1025] {
        let mut encoder: Encoder = Encoder::default();
        encoder.len(length).unwrap();
        for index in 0..length {
            encoder.u32(u32::try_from(index).unwrap());
        }
        let bytes = encoder.finish();
        let mut decoder: Decoder = Decoder::new(&bytes).unwrap();
        let values = decoder.vec(Decoder::u32).unwrap();
        assert_eq!(
            values,
            (0..u32::try_from(length).unwrap()).collect::<Vec<_>>()
        );
        assert_eq!(values.capacity(), length);
        decoder.finish().unwrap();
    }
}

#[test]
fn a_declared_large_list_still_stops_at_the_first_bad_item() {
    let mut encoder: Encoder = Encoder::default();
    encoder.len(MAX_COLLECTION_ITEMS).unwrap();
    encoder.bool(true);
    encoder.u8(2);
    let bytes = encoder.finish();
    let mut decoder: Decoder = Decoder::new(&bytes).unwrap();
    let mut visits = 0;
    let result = decoder.vec(|decoder| {
        visits += 1;
        decoder.bool()
    });
    assert_eq!(result, Err(CodecError::InvalidBoolean));
    assert_eq!(visits, 2);
}

#[test]
fn oversized_and_truncated_counts_are_refused_before_decoding_items() {
    for bytes in [
        vec![0, 1],
        u32::try_from(MAX_COLLECTION_ITEMS + 1)
            .unwrap()
            .to_le_bytes()
            .to_vec(),
    ] {
        let mut decoder: Decoder = Decoder::new(&bytes).unwrap();
        assert!(
            decoder
                .vec::<u8>(|_| panic!("invalid count must be refused"))
                .is_err()
        );
    }
}

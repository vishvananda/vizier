use super::{Decoder, Encoder, NumberExpr, decode_number, encode_number};

pub(crate) fn graveyard_count_tag_roundtrips_and_refuses_unknown_type_masks() {
    crate::characteristic_source_graveyard_tests::source_controller_graveyard_cards_have_a_stable_runtime_tag();
    for kind in crate::PermanentType::ALL {
        let number = NumberExpr::Extension(crate::NumberQuery::GraveyardCardTypeCount(kind));
        let mut encoder = Encoder::default();
        encode_number(&mut encoder, &number, 0).unwrap();
        let bytes = encoder.finish();
        assert_eq!(bytes, [10, kind.runtime_bit()]);
        let mut decoder = Decoder::new(&bytes).unwrap();
        assert_eq!(decode_number(&mut decoder, 0).unwrap(), number);
        decoder.finish().unwrap();
    }
    for bytes in [[10, 0], [10, 3], [10, 255], [255, 1]] {
        assert!(decode_number(&mut Decoder::new(&bytes).unwrap(), 0).is_err());
    }
}

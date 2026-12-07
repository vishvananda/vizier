use super::{Decoder, Encoder, NumberExpr, decode_number, encode_number};

pub(crate) fn color_count_tag_roundtrips_and_refuses_unknown_masks() {
    super::trigger_capture::tests::replicate_operands_roundtrip_with_stable_mana_tag_and_unknown_refusal();
    for color in crate::ManaColor::ALL {
        let number =
            NumberExpr::Extension(crate::NumberQuery::ControlledColoredCreaturesCount(color));
        let mut encoder = Encoder::default();
        encode_number(&mut encoder, &number, 0).unwrap();
        let bytes = encoder.finish();
        assert_eq!(bytes, [8, color.runtime_bit()]);
        let mut decoder = Decoder::new(&bytes).unwrap();
        assert_eq!(decode_number(&mut decoder, 0).unwrap(), number);
        decoder.finish().unwrap();
    }
    for bytes in [[8, 0], [8, 3], [8, 255], [255, 1]] {
        assert!(decode_number(&mut Decoder::new(&bytes).unwrap(), 0).is_err());
    }
    // Existing numeric query tags retain both their meaning and operand width.
    for (number, bytes) in [
        (
            NumberExpr::Extension(crate::NumberQuery::TimesKicked(0x0102)),
            vec![6, 2, 1],
        ),
        (
            NumberExpr::Extension(crate::NumberQuery::ControllerAttackingCreatureCount),
            vec![7],
        ),
    ] {
        let mut encoder = Encoder::default();
        encode_number(&mut encoder, &number, 0).unwrap();
        assert_eq!(encoder.finish(), bytes);
        let mut decoder = Decoder::new(&bytes).unwrap();
        assert_eq!(decode_number(&mut decoder, 0).unwrap(), number);
        decoder.finish().unwrap();
    }
    let mut encoder = Encoder::default();
    let previous = NumberExpr::Extension(crate::NumberQuery::ControlledCreaturesWithCounterCount(
        crate::CounterKind::PlusOnePlusOne,
    ));
    encode_number(&mut encoder, &previous, 0).unwrap();
    assert_eq!(encoder.finish()[0], 5);
}

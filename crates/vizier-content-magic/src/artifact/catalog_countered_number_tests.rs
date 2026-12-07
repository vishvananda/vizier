use super::{Decoder, Encoder, NumberExpr};

pub(super) fn assert_countered_number_contract() {
    for counter in [
        crate::CounterKind::PlusOnePlusOne,
        crate::CounterKind::PlusTwoPlusTwo,
    ] {
        let number = NumberExpr::Extension(
            crate::NumberQuery::ControlledCreaturesWithCounterCount(counter),
        );
        let mut encoder = Encoder::default();
        super::super::values::encode_number(&mut encoder, &number, 0).unwrap();
        let bytes = encoder.finish();
        assert_eq!(bytes[0], 5);
        assert_eq!(&bytes[1..], &counter.runtime_tag().to_le_bytes());
        let mut decoder = Decoder::new(&bytes).unwrap();
        assert_eq!(
            super::super::values::decode_number(&mut decoder, 0).unwrap(),
            number
        );
        decoder.finish().unwrap();
        assert!(!crate::artifact::catalog::validation::valid_mana_value_expression(&number));
        assert!(!crate::artifact::catalog::validation::valid_positive_cost_expression(&number));
        assert!(!crate::artifact::catalog::validation::valid_nonnegative_cost_expression(&number));
    }
    let mut encoder = Encoder::default();
    encoder.u8(5);
    encoder.i64(-1);
    let bytes = encoder.finish();
    assert!(super::super::values::decode_number(&mut Decoder::new(&bytes).unwrap(), 0).is_err());
}

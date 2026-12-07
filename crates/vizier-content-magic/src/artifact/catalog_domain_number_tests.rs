use super::{Decoder, Encoder, NumberExpr, decode_number, encode_number};

pub(crate) fn domain_numeric_tag_roundtrips_and_is_not_an_announcement_cost() {
    let number = NumberExpr::Extension(crate::NumberQuery::ControlledBasicLandTypeCount);
    let mut encoder = Encoder::default();
    encode_number(&mut encoder, &number, 0).unwrap();
    let bytes = encoder.finish();
    assert_eq!(bytes, [12]);
    let mut decoder = Decoder::new(&bytes).unwrap();
    assert_eq!(decode_number(&mut decoder, 0).unwrap(), number);
    decoder.finish().unwrap();
    for tag in [0, 13, 255] {
        assert!(decode_number(&mut Decoder::new(&[tag]).unwrap(), 0).is_err());
    }
    assert!(!super::super::validation::valid_mana_value_expression(
        &number
    ));
    assert!(!super::super::validation::valid_positive_cost_expression(
        &number
    ));
    assert!(!super::super::validation::valid_nonnegative_cost_expression(&number));
}

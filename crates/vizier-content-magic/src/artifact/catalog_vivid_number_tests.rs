use super::{Decoder, Encoder, NumberExpr};

pub(crate) fn vivid_number_preserves_its_tag_and_refuses_unbound_costs_and_unknown_tags() {
    let number = NumberExpr::Extension(crate::NumberQuery::ControlledPermanentColorCount);
    let mut encoder = Encoder::default();
    super::super::values::encode_number(&mut encoder, &number, 0).unwrap();
    let bytes = encoder.finish();
    assert_eq!(bytes, [9]);
    let mut decoder = Decoder::new(&bytes).unwrap();
    assert_eq!(
        super::super::values::decode_number(&mut decoder, 0).unwrap(),
        number
    );
    decoder.finish().unwrap();
    for tag in [0, 10, 255] {
        assert!(
            super::super::values::decode_number(&mut Decoder::new(&[tag]).unwrap(), 0).is_err()
        );
    }
    assert!(!super::super::validation::valid_mana_value_expression(
        &number
    ));
    assert!(!super::super::validation::valid_positive_cost_expression(
        &number
    ));
    assert!(!super::super::validation::valid_nonnegative_cost_expression(&number));
}

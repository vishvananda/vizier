use super::{Decoder, Encoder, NumberExpr, NumberVariable};

pub(super) fn speed_number_preserves_tags_and_rejects_unbound_costs() {
    for (tag, variable) in [
        (1, NumberVariable::Star),
        (2, NumberVariable::ChosenX),
        (3, NumberVariable::TargetManaValue),
        (4, NumberVariable::ControllerSpeed),
    ] {
        let number = NumberExpr::Variable(variable);
        let mut encoder = Encoder::default();
        super::super::values::encode_number(&mut encoder, &number, 0).unwrap();
        let bytes = encoder.finish();
        assert_eq!(bytes, [2, tag]);
        let mut decoder = Decoder::new(&bytes).unwrap();
        assert_eq!(
            super::super::values::decode_number(&mut decoder, 0).unwrap(),
            number
        );
        decoder.finish().unwrap();
    }
    for tag in [0, 5, 255] {
        assert!(
            super::super::values::decode_number(&mut Decoder::new(&[2, tag]).unwrap(), 0).is_err()
        );
    }
    let speed = NumberExpr::Variable(NumberVariable::ControllerSpeed);
    assert!(!crate::artifact::catalog::validation::valid_mana_value_expression(&speed));
    assert!(!crate::artifact::catalog::validation::valid_positive_cost_expression(&speed));
    assert!(!crate::artifact::catalog::validation::valid_nonnegative_cost_expression(&speed));
    super::countered_number_tests::assert_countered_number_contract();
    super::super::values::colored_number_tests::color_count_tag_roundtrips_and_refuses_unknown_masks();
}

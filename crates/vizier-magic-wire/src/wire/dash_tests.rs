use vizier_magic::state::{DashCost, StackChoices};

pub(super) fn election_roundtrips() {
    for dashed in [DashCost::Unpaid, DashCost::Paid] {
        let choices = StackChoices {
            dashed,
            ..Default::default()
        };
        let encoded = crate::wire::object::encode_choices(&choices);
        assert_eq!(
            crate::wire::object::decode_choices(encoded).unwrap(),
            choices
        );
        assert_eq!(
            super::dash_cost::decode(super::dash_cost::encode(dashed)).unwrap(),
            dashed
        );
    }
    let mut invalid = crate::wire::object::encode_choices(&StackChoices::default());
    invalid.dashed = 2;
    assert!(crate::wire::object::decode_choices(invalid).is_err());
    assert!(super::dash_cost::decode(u32::MAX).is_err());
}

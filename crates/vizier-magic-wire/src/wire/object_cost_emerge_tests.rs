use vizier_magic::state::StackChoices;

pub(crate) fn casting_choice_roundtrips_and_unknown_tags_refuse() {
    for emerged in [false, true] {
        let choices = StackChoices {
            emerged: emerged.into(),
            ..Default::default()
        };
        let wire = crate::wire::object::encode_choices(&choices);
        assert_eq!(wire.emerged, u32::from(emerged));
        assert_eq!(crate::wire::object::decode_choices(wire).unwrap(), choices);
    }
    for tag in [2, u32::MAX] {
        let mut wire = crate::wire::object::encode_choices(&StackChoices::default());
        wire.emerged = tag;
        assert!(crate::wire::object::decode_choices(wire).is_err());
    }
}

//! Both serialization boundaries retain the same typed election.
pub(in crate::wire) fn election_roundtrips_execution_and_recipient_graph() {
    use vizier_magic::state::StackChoices;
    for web_slinging in [false, true] {
        let choices = StackChoices {
            web_slinging,
            ..Default::default()
        };
        let wire = crate::wire::object::encode_choices(&choices);
        assert_eq!(wire.web_slinging, u32::from(web_slinging));
        assert_eq!(crate::wire::object::decode_choices(wire).unwrap(), choices);
        let encoded = vizier_protocol::vizier::recipient::v1::Choices {
            web_slinging: u32::from(web_slinging),
            ..Default::default()
        };
        let semantic = super::choices::decode(encoded.clone(), &|_| unreachable!()).unwrap();
        assert_eq!(semantic.web_slinging, web_slinging);
        assert_eq!(super::choices::encode(&semantic).unwrap(), encoded);
    }
    for tag in [2, u32::MAX] {
        let mut native = crate::wire::object::encode_choices(&StackChoices::default());
        native.web_slinging = tag;
        assert!(crate::wire::object::decode_choices(native).is_err());
        let encoded = vizier_protocol::vizier::recipient::v1::Choices {
            web_slinging: tag,
            ..Default::default()
        };
        assert!(super::choices::decode(encoded, &|_| unreachable!()).is_err());
    }
}

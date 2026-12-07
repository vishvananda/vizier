//! Both serialization boundaries retain the same typed election.
pub(in crate::wire) fn election_roundtrips_execution_and_recipient_graph() {
    use vizier_magic::state::StackChoices;
    for surged in [false, true] {
        let choices = StackChoices {
            surged: surged.into(),
            ..Default::default()
        };
        let wire = crate::wire::object::encode_choices(&choices);
        assert_eq!(wire.surged, u32::from(surged));
        assert_eq!(crate::wire::object::decode_choices(wire).unwrap(), choices);
        let encoded = vizier_protocol::vizier::recipient::v1::Choices {
            surged: u32::from(surged),
            ..Default::default()
        };
        let semantic = super::choices::decode(encoded.clone(), &|_| unreachable!()).unwrap();
        assert_eq!(semantic.surged.is_paid(), surged);
        assert_eq!(super::choices::encode(&semantic).unwrap(), encoded);
    }
    for tag in [2, u32::MAX] {
        let mut native = crate::wire::object::encode_choices(&StackChoices::default());
        native.surged = tag;
        assert!(crate::wire::object::decode_choices(native).is_err());
        let encoded = vizier_protocol::vizier::recipient::v1::Choices {
            surged: tag,
            ..Default::default()
        };
        assert!(super::choices::decode(encoded, &|_| unreachable!()).is_err());
    }
}

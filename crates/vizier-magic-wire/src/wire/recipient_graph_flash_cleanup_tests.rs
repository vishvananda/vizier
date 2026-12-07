//! The independent root preserves the same closed casting fact as the authoritative state.
pub(crate) fn cleanup_casting_fact_roundtrips_and_refuses_unknown_tags() {
    for value in [0, 1] {
        let input = vizier_protocol::vizier::recipient::v1::Choices {
            cast_outside_sorcery_timing: value,
            ..Default::default()
        };
        let decoded = super::decode(input, &|_| unreachable!()).unwrap();
        assert_eq!(decoded.cast_outside_sorcery_timing.is_outside(), value == 1);
        assert_eq!(
            super::encode(&decoded).unwrap().cast_outside_sorcery_timing,
            value
        );
    }
    for value in [2, 256, u32::MAX] {
        let input = vizier_protocol::vizier::recipient::v1::Choices {
            cast_outside_sorcery_timing: value,
            ..Default::default()
        };
        assert!(super::decode(input, &|_| unreachable!()).is_err());
    }
}

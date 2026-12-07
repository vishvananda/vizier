use super::*;

pub(crate) fn life_threshold_roundtrip_preserves_value_and_negation_and_refuses_unknown_tag() {
    for threshold in [0, 3, 5, 7, i64::MAX] {
        for negated in [false, true] {
            let condition = PermanentSetCondition {
                quantifier: PermanentSetQuantifier::SourceControllerLifeAtMost(threshold),
                predicate: PermanentSetPredicate::default(),
                negated,
            };
            let mut encoder = Encoder::default();
            encode(&mut encoder, &condition).unwrap();
            let bytes = encoder.finish();
            let mut decoder = Decoder::new(&bytes).unwrap();
            assert_eq!(decode(&mut decoder, true).unwrap(), condition);
            decoder.finish().unwrap();
            let mut unknown = bytes;
            assert_eq!(unknown[19], 18);
            unknown[19] = 255;
            assert!(decode(&mut Decoder::new(&unknown).unwrap(), true).is_err());
            let invalid = PermanentSetCondition {
                predicate: PermanentSetPredicate {
                    nontoken: true,
                    ..Default::default()
                },
                ..condition
            };
            let mut encoder = Encoder::default();
            encode(&mut encoder, &invalid).unwrap();
            assert!(decode(&mut Decoder::new(&encoder.finish()).unwrap(), true).is_err());
        }
    }
}

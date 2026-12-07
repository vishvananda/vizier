use super::*;

pub(crate) fn hand_empty_condition_round_trips_and_refuses_invalid_predicates_and_tags() {
    for negated in [false, true] {
        let condition = PermanentSetCondition {
            quantifier: PermanentSetQuantifier::SourceControllerHandEmpty,
            predicate: PermanentSetPredicate::default(),
            negated,
        };
        let mut encoder = Encoder::default();
        encode(&mut encoder, &condition).unwrap();
        let bytes = encoder.finish();
        let mut decoder = Decoder::new(&bytes).unwrap();
        assert_eq!(decode(&mut decoder, true).unwrap(), condition);
        decoder.finish().unwrap();
        let mut invalid_tag = bytes.clone();
        // Four empty ID vectors, no controller, then Some(quantifier).
        assert_eq!(invalid_tag[19], 13);
        invalid_tag[19] = 255;
        assert!(decode(&mut Decoder::new(&invalid_tag).unwrap(), true).is_err());
        let invalid = PermanentSetCondition {
            predicate: PermanentSetPredicate {
                controller: Some(PermanentSetController::SourceController),
                ..PermanentSetPredicate::default()
            },
            ..condition
        };
        let mut encoder = Encoder::default();
        encode(&mut encoder, &invalid).unwrap();
        assert!(decode(&mut Decoder::new(&encoder.finish()).unwrap(), true).is_err());
    }
}

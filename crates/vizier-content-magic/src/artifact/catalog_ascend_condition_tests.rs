use super::*;

pub(super) fn blessing_condition_round_trips_and_rejects_permanent_predicates() {
    for negated in [false, true] {
        let condition = PermanentSetCondition {
            quantifier: PermanentSetQuantifier::SourceControllerHasCitysBlessing,
            predicate: PermanentSetPredicate::default(),
            negated,
        };
        let mut encoder = Encoder::default();
        encode(&mut encoder, &condition).unwrap();
        let bytes = encoder.finish();
        let mut decoder = Decoder::new(&bytes).unwrap();
        assert_eq!(decode(&mut decoder, true).unwrap(), condition);
        decoder.finish().unwrap();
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

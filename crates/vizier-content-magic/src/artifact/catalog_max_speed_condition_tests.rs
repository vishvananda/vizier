use super::*;

pub(super) fn max_speed_condition_round_trips_with_a_distinct_tag() {
    let condition = PermanentSetCondition {
        quantifier: PermanentSetQuantifier::SourceControllerMaxSpeed,
        predicate: PermanentSetPredicate::default(),
        negated: false,
    };
    let mut encoder = Encoder::default();
    encode(&mut encoder, &condition).unwrap();
    let bytes = encoder.finish();
    assert_eq!(bytes[19], 10);
    let mut decoder = Decoder::new(&bytes).unwrap();
    assert_eq!(decode(&mut decoder, true).unwrap(), condition);
    decoder.finish().unwrap();
    let invalid = PermanentSetCondition {
        predicate: PermanentSetPredicate {
            nontoken: true,
            ..PermanentSetPredicate::default()
        },
        ..condition
    };
    let mut encoder = Encoder::default();
    encode(&mut encoder, &invalid).unwrap();
    assert!(decode(&mut Decoder::new(&encoder.finish()).unwrap(), true).is_err());
}

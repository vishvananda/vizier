use super::*;

pub(super) fn story_condition_round_trips_and_rejects_permanent_predicates() {
    for negated in [false, true] {
        let condition = PermanentSetCondition {
            quantifier: PermanentSetQuantifier::SourceControllerHasEnduringStory,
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

#[test]
fn story_and_life_threshold_conditions_keep_distinct_wire_meanings() {
    let mut encodings = Vec::new();
    for quantifier in [
        PermanentSetQuantifier::SourceControllerLifeAtMost(5),
        PermanentSetQuantifier::SourceControllerHasEnduringStory,
    ] {
        let condition = PermanentSetCondition {
            quantifier,
            predicate: PermanentSetPredicate::default(),
            negated: false,
        };
        let mut encoder = Encoder::default();
        encode(&mut encoder, &condition).unwrap();
        let bytes = encoder.finish();
        let mut decoder = Decoder::new(&bytes).unwrap();
        assert_eq!(decode(&mut decoder, true).unwrap(), condition);
        decoder.finish().unwrap();
        encodings.push(bytes);
    }
    assert_eq!(
        encodings[0][19], 18,
        "retain the published life threshold tag"
    );
    assert_eq!(encodings[1][19], 19, "append the story tag");
    let mut unknown = encodings.pop().unwrap();
    unknown[19] = 20;
    assert!(decode(&mut Decoder::new(&unknown).unwrap(), true).is_err());
}

use super::*;

pub(super) fn graveyard_card_type_threshold_round_trips_and_rejects_permanent_predicates() {
    let condition = PermanentSetCondition {
        quantifier: PermanentSetQuantifier::SourceControllerGraveyardCardTypesAtLeast(4),
        predicate: PermanentSetPredicate::default(),
        negated: false,
    };
    let mut encoder = Encoder::default();
    encode(&mut encoder, &condition).expect("encode threshold");
    let bytes = encoder.finish();
    let mut decoder = Decoder::new(&bytes).expect("decoder");
    assert_eq!(
        decode(&mut decoder, true).expect("decode threshold"),
        condition
    );
    decoder.finish().expect("complete threshold");

    let invalid = PermanentSetCondition {
        predicate: PermanentSetPredicate {
            controller: Some(PermanentSetController::SourceController),
            ..PermanentSetPredicate::default()
        },
        ..condition
    };
    let mut encoder = Encoder::default();
    encode(&mut encoder, &invalid).expect("encode malformed threshold");
    assert!(decode(&mut Decoder::new(&encoder.finish()).expect("decoder"), true).is_err());
}

#[test]
fn delirium_and_threshold_keep_distinct_catalog_tags() {
    let make = |quantifier| PermanentSetCondition {
        quantifier,
        predicate: PermanentSetPredicate::default(),
        negated: false,
    };
    let threshold = make(PermanentSetQuantifier::SourceControllerGraveyardCardCountAtLeast(4));
    let delirium = make(PermanentSetQuantifier::SourceControllerGraveyardCardTypesAtLeast(4));
    let mut encodings = Vec::new();
    for condition in [&threshold, &delirium] {
        let mut encoder = Encoder::default();
        encode(&mut encoder, condition).unwrap();
        let bytes = encoder.finish();
        let mut decoder = Decoder::new(&bytes).unwrap();
        assert_eq!(decode(&mut decoder, true).unwrap(), *condition);
        decoder.finish().unwrap();
        encodings.push(bytes);
    }
    assert_ne!(encodings[0], encodings[1]);
    assert_eq!(
        encodings[0][19], 7,
        "target's card-count tag stays reserved"
    );
    assert_eq!(encodings[1][19], 8);
}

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

pub(crate) fn hand_threshold_round_trips_and_refuses_invalid_values() {
    for (threshold, tag) in [
        (
            PermanentSetQuantifier::SourceControllerHandSizeAtLeast
                as fn(u32) -> PermanentSetQuantifier,
            25,
        ),
        (
            PermanentSetQuantifier::SourceControllerCardsDrawnThisTurnAtLeast,
            27,
        ),
        (
            |minimum| {
                PermanentSetQuantifier::SourceControllerSpellsCastThisTurnAtLeast(None, minimum)
            },
            28,
        ),
        (
            |minimum| {
                PermanentSetQuantifier::SourceControllerSpellsCastThisTurnAtLeast(
                    Some(crate::SpellCastQualifier::Noncreature),
                    minimum,
                )
            },
            28,
        ),
    ] {
        for minimum in [1, 2, u32::MAX] {
            for negated in [false, true] {
                let condition = PermanentSetCondition {
                    quantifier: threshold(minimum),
                    predicate: PermanentSetPredicate::default(),
                    negated,
                };
                let mut encoder = Encoder::default();
                encode(&mut encoder, &condition).unwrap();
                let bytes = encoder.finish();
                assert_eq!(bytes[19], tag);
                let mut decoder = Decoder::new(&bytes).unwrap();
                assert_eq!(decode(&mut decoder, true).unwrap(), condition);
                decoder.finish().unwrap();
                if tag == 28 {
                    let mut invalid_qualifier = bytes.clone();
                    invalid_qualifier[20] = 255;
                    assert!(decode(&mut Decoder::new(&invalid_qualifier).unwrap(), true).is_err());
                }
                let mut unknown = bytes;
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
        let zero = PermanentSetCondition {
            quantifier: threshold(0),
            predicate: PermanentSetPredicate::default(),
            negated: false,
        };
        let mut encoder = Encoder::default();
        encode(&mut encoder, &zero).unwrap();
        assert!(decode(&mut Decoder::new(&encoder.finish()).unwrap(), true).is_err());
    }
}
pub(crate) fn source_equipped_round_trips_and_rejects_invalid_predicates() {
    for negated in [false, true] {
        let condition = PermanentSetCondition {
            quantifier: PermanentSetQuantifier::SourceEquipped,
            predicate: PermanentSetPredicate::default(),
            negated,
        };
        let mut encoder = Encoder::default();
        encode(&mut encoder, &condition).unwrap();
        let bytes = encoder.finish();
        assert_eq!(bytes[19], 26);
        let mut decoder = Decoder::new(&bytes).unwrap();
        assert_eq!(decode(&mut decoder, true).unwrap(), condition);
        decoder.finish().unwrap();
        let mut unknown = bytes;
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

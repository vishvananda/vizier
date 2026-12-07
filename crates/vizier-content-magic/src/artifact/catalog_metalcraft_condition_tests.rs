use super::*;

pub(super) fn counted_permanent_conditions_round_trip_with_colors_and_distinct_thresholds() {
    let mut encodings = Vec::new();
    for count in [2, 3, 4] {
        for color in [
            None,
            Some(PermanentSetColor::Constant(ManaColor::Blue)),
            Some(PermanentSetColor::SourceChosenColor { slot: 2 }),
        ] {
            let condition = PermanentSetCondition {
                quantifier: PermanentSetQuantifier::CountAtLeast(count),
                negated: true,
                predicate: PermanentSetPredicate {
                    card_types: vec![crate::CardTypeId::from_index(0)],
                    controller: Some(PermanentSetController::SourceController),
                    color,
                    ..PermanentSetPredicate::default()
                },
            };
            let mut encoder = Encoder::default();
            encode(&mut encoder, &condition).unwrap();
            let bytes = encoder.finish();
            let mut decoder = Decoder::new(&bytes).unwrap();
            assert_eq!(decode(&mut decoder, true).unwrap(), condition);
            decoder.finish().unwrap();
            assert!(!encodings.contains(&bytes));
            encodings.push(bytes);
        }
    }
}

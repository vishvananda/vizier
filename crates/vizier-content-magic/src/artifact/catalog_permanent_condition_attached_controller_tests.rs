use super::*;

pub(super) fn attached_object_controller_has_a_stable_round_trip_tag_and_unknown_tags_are_refused()
{
    let condition = PermanentSetCondition {
        predicate: PermanentSetPredicate {
            controller: Some(PermanentSetController::AttachedObjectController),
            ..PermanentSetPredicate::default()
        },
        quantifier: PermanentSetQuantifier::AnyPermanent,
        negated: false,
    };
    let mut encoder = Encoder::default();
    encode(&mut encoder, &condition).expect("encode attached-object controller");
    let bytes = encoder.finish();
    assert_eq!(bytes[17..=18], [1, 4], "new controller tag");
    let mut decoder = Decoder::new(&bytes).expect("decoder");
    assert_eq!(
        decode(&mut decoder, true).expect("decode attached-object controller"),
        condition
    );
    decoder.finish().expect("consumed condition");

    let mut unknown = bytes;
    unknown[18] = 99;
    assert!(decode(&mut Decoder::new(&unknown).expect("decoder"), true).is_err());
}

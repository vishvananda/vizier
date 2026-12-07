use super::*;

pub(super) fn attached_other_aura_condition_round_trips_with_its_own_tag() {
    let condition = PermanentSetCondition {
        predicate: PermanentSetPredicate::default(),
        quantifier: PermanentSetQuantifier::AttachedObjectHasOtherAura,
        negated: false,
    };
    let mut encoder = Encoder::default();
    encode(&mut encoder, &condition).expect("encode attached Aura condition");
    let bytes = encoder.finish();
    let mut decoder = Decoder::new(&bytes).expect("decoder");
    assert_eq!(
        decode(&mut decoder, true).expect("decode attached Aura condition"),
        condition
    );
    decoder.finish().expect("consumed complete condition");
    assert_eq!(
        bytes[19], 22,
        "new tag is separate from attached-card-type tag 20"
    );
    for malformed in [
        PermanentSetCondition {
            negated: true,
            ..condition.clone()
        },
        PermanentSetCondition {
            predicate: PermanentSetPredicate {
                exclude_source: true,
                ..PermanentSetPredicate::default()
            },
            ..condition
        },
    ] {
        let mut encoder = Encoder::default();
        encode(&mut encoder, &malformed).expect("encode malformed condition");
        assert!(decode(&mut Decoder::new(&encoder.finish()).unwrap(), true).is_err());
    }
    let mut unknown_tag = bytes;
    unknown_tag[19] = u8::MAX;
    assert!(decode(&mut Decoder::new(&unknown_tag).unwrap(), true).is_err());
}

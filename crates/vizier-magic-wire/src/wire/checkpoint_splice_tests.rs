use super::*;

pub(super) fn stored_splice_payment_round_trip() {
    let choice = crate::ManaPaymentChoice::Splice {
        source: ObjectId::from_parts(13, 2),
        ability_ordinal: 3,
    };
    let encoded = super::payment::encode_stored_payment(DecisionId(42), StateRevision(24), &choice);
    assert_eq!(
        super::payment::decode_stored_payment(encoded).expect("splice choice"),
        choice
    );
}

use crate::evidence::*;
use std::collections::BTreeMap;
use vizier_core::{CanonicalHasher, Hash256};
#[test]
fn duplicates_do_not_replace_or_remove_retained_records() {
    let mut records = BTreeMap::new();
    insert_record(&mut records, "card", Hash256([1; 32])).unwrap();
    assert_eq!(
        insert_record(&mut records, "card", Hash256([2; 32])),
        Err(RecordError::Duplicate("card"))
    );
    assert_eq!(records, BTreeMap::from([("card", Hash256([1; 32]))]));
}
#[test]
fn exact_evidence_matching_distinguishes_missing_stale_and_unexpected() {
    let expected = BTreeMap::from([("card", Hash256([1; 32]))]);
    assert_eq!(
        verify_records(&BTreeMap::new(), &expected),
        Err(RecordError::Missing("card"))
    );
    assert_eq!(
        verify_records(&BTreeMap::from([("card", Hash256::ZERO)]), &expected),
        Err(RecordError::Stale("card"))
    );
    let mut extra = expected.clone();
    extra.insert("other", Hash256::ZERO);
    assert_eq!(
        verify_records(&extra, &expected),
        Err(RecordError::Unexpected("other"))
    );
    verify_records(&expected, &expected).unwrap();
}
#[test]
fn canonical_records_keep_order_count_keys_and_lowercase_digests() {
    let values = [("b", Hash256([2; 32])), ("a", Hash256([1; 32]))];
    let mut hash = CanonicalHasher::new(b"evidence-extraction-proof");
    hash_records(&mut hash, &BTreeMap::from(values), |hash, key| {
        hash.bytes(key.as_bytes());
    });
    let mut old = CanonicalHasher::new(b"evidence-extraction-proof");
    old.u64(2);
    old.bytes(b"a");
    old.hash(Hash256([1; 32]));
    old.bytes(b"b");
    old.hash(Hash256([2; 32]));
    assert_eq!(hash.finish(), old.finish());
    let value = Hash256(std::array::from_fn(|i| u8::try_from(i * 8).unwrap()));
    let text = format_hash(value);
    assert_eq!(parse_hash(&text), Some(value));
    for invalid in [
        text.to_uppercase(),
        "0".repeat(63),
        "f".repeat(65),
        "é".repeat(32),
    ] {
        assert_eq!(parse_hash(&invalid), None);
    }
}

//! Shared retained-evidence checks; games own subjects, keys and hash domains.
use std::collections::BTreeMap;
use vizier_core::{CanonicalHasher, Hash256};
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum RecordError<K> {
    Duplicate(K),
    Missing(K),
    Stale(K),
    Unexpected(K),
}
/// Insert without replacing retained evidence.
/// # Errors
/// Returns the duplicate key without mutating the map.
pub fn insert_record<K: Ord + Clone, V>(
    records: &mut BTreeMap<K, V>,
    key: K,
    value: V,
) -> Result<(), RecordError<K>> {
    match records.entry(key) {
        std::collections::btree_map::Entry::Vacant(entry) => {
            entry.insert(value);
            Ok(())
        }
        std::collections::btree_map::Entry::Occupied(entry) => {
            Err(RecordError::Duplicate(entry.key().clone()))
        }
    }
}
/// Require exact key and subject coverage, in stable key order.
/// # Errors
/// Refuses missing, stale and additional retained records.
pub fn verify_records<K: Ord + Clone, V: PartialEq>(
    actual: &BTreeMap<K, V>,
    expected: &BTreeMap<K, V>,
) -> Result<(), RecordError<K>> {
    for (key, value) in expected {
        match actual.get(key) {
            Some(found) if found == value => {}
            Some(_) => return Err(RecordError::Stale(key.clone())),
            None => return Err(RecordError::Missing(key.clone())),
        }
    }
    if let Some(key) = actual.keys().find(|key| !expected.contains_key(*key)) {
        return Err(RecordError::Unexpected(key.clone()));
    }
    Ok(())
}
pub fn hash_records<K>(
    hash: &mut CanonicalHasher,
    records: &BTreeMap<K, Hash256>,
    mut key: impl FnMut(&mut CanonicalHasher, &K),
) {
    hash.u64(records.len() as u64);
    for (subject, value) in records {
        key(hash, subject);
        hash.hash(*value);
    }
}
#[must_use]
pub fn parse_hash(value: &str) -> Option<Hash256> {
    if value.len() != 64 {
        return None;
    }
    let mut bytes = [0_u8; 32];
    for (index, chunk) in value.as_bytes().as_chunks::<2>().0.iter().enumerate() {
        bytes[index] = (hex_value(chunk[0])? << 4) | hex_value(chunk[1])?;
    }
    Some(Hash256(bytes))
}
#[must_use]
pub fn format_hash(value: Hash256) -> String {
    const HEX: &[u8; 16] = b"0123456789abcdef";
    let mut output = String::with_capacity(64);
    for byte in value.0 {
        output.push(char::from(HEX[usize::from(byte >> 4)]));
        output.push(char::from(HEX[usize::from(byte & 0x0f)]));
    }
    output
}
const fn hex_value(value: u8) -> Option<u8> {
    match value {
        b'0'..=b'9' => Some(value - b'0'),
        b'a'..=b'f' => Some(value - b'a' + 10),
        _ => None,
    }
}

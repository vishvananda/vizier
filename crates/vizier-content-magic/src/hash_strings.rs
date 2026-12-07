use vizier_core::CanonicalHasher;

use super::hash_len;

pub(super) fn hash_strings(hash: &mut CanonicalHasher, values: &[String]) {
    hash_len(hash, values.len());
    for value in values {
        hash.bytes(value.as_bytes());
    }
}

pub(super) fn hash_option_string(hash: &mut CanonicalHasher, value: Option<&str>) {
    match value {
        Some(value) => {
            hash.bool(true);
            hash.bytes(value.as_bytes());
        }
        None => hash.bool(false),
    }
}

use vizier_core::CanonicalHasher;

pub(super) fn hash(hash: &mut CanonicalHasher, threshold: i64) {
    hash.tag(161);
    hash.i64(threshold);
}

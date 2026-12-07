use vizier_core::CanonicalHasher;

pub(super) fn hash_len(hash: &mut CanonicalHasher, length: usize) {
    hash.u64(u64::try_from(length).expect("catalog collection length must fit u64"));
}

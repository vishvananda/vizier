use super::CanonicalHasher;

pub(super) fn hash(hash: &mut CanonicalHasher, card_types: &[String]) {
    hash.tag(255);
    hash.u32(75);
    super::hash_spell_card_types(hash, card_types);
}

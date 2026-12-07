use crate::compiler_splice::{SpliceQualificationSpec, SpliceSpec};
use vizier_core::CanonicalHasher;

pub(super) fn hash(hash: &mut CanonicalHasher, specs: &[SpliceSpec]) {
    if specs.is_empty() {
        return;
    }
    hash.tag(0xF8);
    super::hash_len(hash, specs.len());
    for spec in specs {
        match &spec.qualification {
            SpliceQualificationSpec::CardTypes(types) => {
                hash.tag(0);
                super::hash_strings(hash, types);
            }
            SpliceQualificationSpec::Subtype(subtype) => {
                hash.tag(1);
                hash.bytes(subtype.as_bytes());
            }
        }
        super::hash_mana_source_symbols(hash, &spec.mana_cost);
        if !spec.additional_costs.is_empty() {
            hash.tag(0xF7);
            super::program::costs::hash(hash, &spec.additional_costs);
        }
    }
}

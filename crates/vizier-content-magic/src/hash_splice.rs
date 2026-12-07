use crate::{SpliceDefinition, SpliceQualification};
use vizier_core::CanonicalHasher;

pub(super) fn hash(hash: &mut CanonicalHasher, splices: &[SpliceDefinition]) {
    if splices.is_empty() {
        return;
    }
    hash.tag(0xF8);
    super::hash_len(hash, splices.len());
    for splice in splices {
        match &splice.qualification {
            SpliceQualification::CardTypes(types) => {
                hash.tag(0);
                super::hash_len(hash, types.len());
                for kind in types {
                    hash.u32(kind.index());
                }
            }
            SpliceQualification::Subtype(subtype) => {
                hash.tag(1);
                hash.u32(subtype.index());
            }
        }
        hash.u32(splice.cost.index());
        if !splice.additional_costs.is_empty() {
            hash.tag(0xF7);
            super::additional_costs::hash(hash, &splice.additional_costs);
        }
    }
}

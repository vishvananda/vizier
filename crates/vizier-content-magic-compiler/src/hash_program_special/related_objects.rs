use super::CanonicalHasher;

pub(super) fn hash_selector(
    hash: &mut CanonicalHasher,
    selector: &crate::RelatedObjectSetSelector,
) {
    super::super::hash_effect_recipient(hash, selector.subject);
    hash.i64(selector.relation.runtime_tag());
    if !selector.filters.is_empty() {
        hash.tag(crate::semantic_tag::objects::RELATED_OBJECT_SET_FILTERS);
        super::super::hash_len(hash, selector.filters.len());
        for filter in &selector.filters {
            match filter {
                crate::ObjectSetFilter::BlockedOnlyByThisCombat { blocker } => {
                    hash.tag(1);
                    super::super::hash_effect_recipient(hash, *blocker);
                }
                crate::ObjectSetFilter::BlockingThisCombat => hash.tag(2),
                crate::ObjectSetFilter::WithCardType(card_type) => {
                    hash.tag(3);
                    hash.tag(card_type.runtime_bit());
                }
                crate::ObjectSetFilter::WithoutSubtype(subtype) => {
                    hash.tag(4);
                    hash.bytes(subtype.as_bytes());
                }
            }
        }
    }
}

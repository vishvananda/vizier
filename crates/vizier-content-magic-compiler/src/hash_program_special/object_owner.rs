use vizier_core::CanonicalHasher;

pub(super) fn hash(
    hash: &mut CanonicalHasher,
    object: u16,
    owner: crate::ResolutionObjectOwnerSpec,
    required_region: Option<vizier_rules::RegionKind>,
) {
    hash.tag(crate::semantic_tag::objects::EFFECT_CHANGE_RESOLUTION_OBJECT_OWNER);
    hash.u32(u32::from(object));
    match owner {
        crate::ResolutionObjectOwnerSpec::AbilityController => hash.tag(1),
        crate::ResolutionObjectOwnerSpec::ResolutionObjectOwner(index) => {
            hash.tag(2);
            hash.u32(u32::from(index));
        }
    }
    match required_region {
        Some(region) => {
            hash.tag(1);
            super::super::hash_region_kind(hash, region);
        }
        None => hash.tag(0),
    }
}

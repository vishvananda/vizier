//! Stable opt-in hash tags for alternative costs offered by linked keyword triggers.
use crate::FaceDefinition;
use vizier_core::CanonicalHasher;

pub(super) fn hash(hash: &mut CanonicalHasher, face: &FaceDefinition) {
    if let Some(cost) = face.miracle_cost {
        hash.tag(0xF5);
        hash.u32(cost.index());
    }
    if let Some(cost) = face.madness_cost {
        hash.tag(0xFA);
        hash.u32(cost.index());
    }
}

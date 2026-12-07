//! Canonical encoding of the retained finite object-choice operands.
use super::ObjectSelectionInstruction;
use vizier_core::{CanonicalEncode, CanonicalHasher};
impl CanonicalEncode for ObjectSelectionInstruction {
    fn encode_canonical(&self, hash: &mut CanonicalHasher) {
        hash.value(&self.player);
        hash.u32(u32::from(self.count));
        hash.bool(self.library_owner.is_some());
        hash.bool(self.policy.require_count);
        hash.bool(self.policy.ordered);
        hash.u64(self.candidates.len() as u64);
        for candidate in &self.candidates {
            hash.value(candidate);
        }
        if let Some(owner) = self.library_owner.filter(|owner| *owner != self.player) {
            hash.bytes(b"searched-library-owner-v1");
            hash.value(&owner);
        }
    }
}

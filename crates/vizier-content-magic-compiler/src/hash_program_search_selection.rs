//! One canonical encoding for a resolution-time region selection.
use super::CanonicalHasher;

pub(super) fn hash_choice(hash: &mut CanonicalHasher, choice: &crate::ResolutionObjectChoiceSpec) {
    super::hash_target_spec_predicate(hash, &choice.predicate);
    super::special::hash_trigger_player(hash, choice.source_player);
    super::special::hash_trigger_player(hash, choice.chooser);
    hash.u32(u32::from(choice.minimum));
    hash.u32(u32::from(choice.maximum));
    hash.bool(choice.reveal);
}
